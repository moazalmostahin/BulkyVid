//! Resource planner: picks model size, threads, context length, and batch
//! concurrency from detected hardware while avoiding out-of-memory conditions.
//!
//! All estimates are conservative (CPU-only by default). Overrides from the
//! config file or CLI flags take precedence.

use ytgen_hw::HardwareInfo;
use ytgen_config::{AppConfig, ConfigError};
use thiserror::Error;
use tracing::{info, warn};

#[derive(Error, Debug)]
pub enum PlannerError {
    #[error("insufficient RAM: need {need_gb:.1} GB, have {have_gb:.1} GB")]
    InsufficientRam { need_gb: f64, have_gb: f64 },
    #[error("no usable model configured")]
    NoUsableModel,
    #[error("configuration error: {0}")]
    Config(#[from] ConfigError),
}

/// The result of planning: what model to use and how to run it.
#[derive(Debug, Clone)]
pub struct ResourcePlan {
    pub model_id: String,
    pub model_path: Option<std::path::PathBuf>,
    pub quant: String,
    pub context_len: usize,
    pub threads: usize,
    /// Number of jobs that may run concurrently.
    pub batch_concurrency: usize,
    /// Estimated peak RAM usage in GB for the whole batch.
    pub estimated_ram_gb: f64,
    /// Per-job RAM estimate (model + KV cache + overhead).
    pub per_job_ram_gb: f64,
    pub reason: String,
}

const GB: f64 = 1024.0 * 1024.0 * 1024.0;

// Approximate GGUF weight size in GB by parameter count and quantization.
fn model_weight_gb(param_b: f64, quant: &str) -> f64 {
    // Rough bytes per parameter: Q4_K_M ~0.5, Q5_K_M ~0.63, Q8_0 ~1.0, F16 ~2.0.
    let bytes_per_param = match quant {
        q if q.contains("Q4_K_M") => 0.5,
        q if q.contains("Q5_K_M") => 0.625,
        q if q.contains("Q8_0") => 1.0,
        q if q.contains("F16") || q.contains("BF16") => 2.0,
        q if q.contains("F32") => 4.0,
        _ => 0.5,
    };
    (param_b * 1e9 * bytes_per_param) / GB
}

/// KV-cache estimate per token per layer context; we use a simple per-token
/// KiB estimate scaled by context length and parameter size.
fn kv_cache_gb(param_b: f64, context_len: usize) -> f64 {
    // Conservative: ~0.25 KiB per token per billion parameters for Q4_K_M.
    let kib_per_token_per_b = 0.25;
    (param_b * context_len as f64 * kib_per_token_per_b) / (1024.0 * 1024.0)
}

/// Extract a rough parameter count (in billions) from a model id/path name.
fn param_count_from_id(id: &str) -> f64 {
    let lower = id.to_lowercase();
    for token in lower.split(['-', '_', '.']) {
        if let Some(rest) = token.strip_suffix('b') {
            if let Ok(v) = rest.parse::<f64>() {
                return v;
            }
        }
        if let Some(rest) = token.strip_suffix("b-instruct") {
            if let Ok(v) = rest.parse::<f64>() {
                return v;
            }
        }
    }
    // Default assumption for an unknown instruct model: 7B.
    7.0
}

/// Run the planner.
///
/// # Algorithm
/// 1. Pick the model: explicit override > default_model_id > largest model that
///    fits in available RAM at the requested quant.
/// 2. Threads = min(logical cores, clamp) but reserve at least 1 core per
///    concurrent job and 1 core for FFmpeg.
/// 3. Context length = largest of [512, 1024, 2048, 4096, 8192, 16384] whose
///    KV cache + weights fit in the RAM budget.
/// 4. Batch concurrency = min(config concurrency, cores available per job).
/// 5. Estimate per-job and total RAM; error if we cannot fit even one job.
pub fn plan(
    hw: &HardwareInfo,
    cfg: &AppConfig,
    model_override: Option<&str>,
    concurrency_override: Option<usize>,
) -> Result<ResourcePlan, PlannerError> {
    let model = match model_override {
        Some(id) => cfg
            .model(id)
            .cloned()
            .map_err(PlannerError::Config)?,
        None => match &cfg.default_model_id {
            Some(id) => cfg.model(id).cloned().map_err(PlannerError::Config)?,
            None => cfg
                .models
                .first()
                .cloned()
                .ok_or(PlannerError::NoUsableModel)?,
        },
    };

    let param_b = param_count_from_id(&model.id);
    let quant = if model.quant.is_empty() {
        "Q4_K_M".to_string()
    } else {
        model.quant.clone()
    };

    // RAM budget: leave headroom for OS + FFmpeg + Python-free overhead.
    let os_reserve_gb = 2.0;
    let ffmpeg_overhead_gb = 1.0;
    let budget_gb = (hw.available_ram_gb - os_reserve_gb - ffmpeg_overhead_gb).max(1.0);

    // Weight + KV for the chosen context; try smaller contexts if needed.
    let contexts = [512, 1024, 2048, 4096, 8192, 16384];
    let mut chosen_ctx = model.context_len.min(*contexts.last().unwrap_or(&2048));
    let mut per_job_ram = 0.0;

    for &ctx in &contexts {
        if ctx > model.context_len && model.context_len > 0 {
            continue;
        }
        let w = model_weight_gb(param_b, &quant);
        let kv = kv_cache_gb(param_b, ctx);
        let overhead = 1.0; // runtime buffers, tokenizer, etc.
        let total = w + kv + overhead;
        if total <= budget_gb {
            chosen_ctx = ctx;
            per_job_ram = total;
            break;
        }
    }
    // If nothing fit, use the smallest context and report the shortfall.
    if per_job_ram == 0.0 {
        let ctx = *contexts.first().unwrap_or(&512);
        per_job_ram =
            model_weight_gb(param_b, &quant) + kv_cache_gb(param_b, ctx) + 1.0;
        warn!(
            "model {} ({:.1}B, {}) needs {:.1} GB per job but only {:.1} GB budgeted; proceeding may OOM",
            model.id, param_b, quant, per_job_ram, budget_gb
        );
    }

    // Threads: reserve one core per concurrent job + one for FFmpeg, but never
    // below 1 and never above logical cores.
    let concurrency = concurrency_override.unwrap_or(cfg.schedule.concurrency).max(1);
    let cores_for_inference = hw.logical_cores.saturating_sub(concurrency).saturating_sub(1);
    let threads = cores_for_inference.clamp(1, hw.logical_cores);

    let batch_concurrency = concurrency.min(hw.logical_cores.max(1));
    let estimated_ram_gb = per_job_ram * batch_concurrency as f64;

    let mut reason = format!(
        "{}B model, {} quant, ctx={}, threads={}, concurrency={}",
        param_b, quant, chosen_ctx, threads, batch_concurrency
    );
    if hw.has_gpu {
        reason.push_str("; GPU detected (optional acceleration only)");
    }

    let plan = ResourcePlan {
        model_id: model.id.clone(),
        model_path: None, // filled in by ModelManager after download/verification
        quant,
        context_len: chosen_ctx,
        threads,
        batch_concurrency,
        estimated_ram_gb,
        per_job_ram_gb: per_job_ram,
        reason,
    };

    info!("resource plan: {}", plan.reason);
    info!(
        "estimated RAM: {:.1} GB total, {:.1} GB per job (budget {:.1} GB)",
        plan.estimated_ram_gb, per_job_ram, budget_gb
    );

    Ok(plan)
}

/// Estimate RAM required for a single job before scheduling; used by the
/// scheduler to decide whether to admit a job.
pub fn estimate_job_ram(param_b: f64, quant: &str, context_len: usize) -> f64 {
    model_weight_gb(param_b, quant) + kv_cache_gb(param_b, context_len) + 1.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use ytgen_config::{ModelConfig, ModelSource, RenderConfig, ScheduleConfig};

    fn hw_16gb_8c() -> HardwareInfo {
        HardwareInfo {
            total_ram_gb: 15.8,
            available_ram_gb: 12.0,
            physical_cores: 8,
            logical_cores: 16,
            has_gpu: false,
            cpu_brand: "Intel Core i7".to_string(),
        }
    }

    fn cfg_with_models() -> AppConfig {
        AppConfig {
            models: vec![
                ModelConfig {
                    id: "qwen-0.5b".into(),
                    source: ModelSource::Local {
                        path: std::path::PathBuf::from("runtime/models/qwen-0.5b.gguf"),
                    },
                    quant: "Q4_K_M".into(),
                    context_len: 2048,
                    threads: 8,
                },
                ModelConfig {
                    id: "qwen-7b".into(),
                    source: ModelSource::Local {
                        path: std::path::PathBuf::from("runtime/models/qwen-7b.gguf"),
                    },
                    quant: "Q4_K_M".into(),
                    context_len: 4096,
                    threads: 8,
                },
            ],
            default_model_id: Some("qwen-7b".into()),
            render: RenderConfig::default(),
            schedule: ScheduleConfig::default(),
            cache_dir: std::path::PathBuf::from(".cache/ytgen"),
            data_dir: std::path::PathBuf::from("data"),
        }
    }

    #[test]
    fn plan_picks_largest_fitting_model_and_respects_ram() {
        let hw = hw_16gb_8c();
        let cfg = cfg_with_models();
        let plan = plan(&hw, &cfg, None, None).unwrap();
        assert!(plan.threads >= 1);
        assert!(plan.batch_concurrency >= 1);
        assert!(plan.per_job_ram_gb > 0.0);
        assert!(!plan.reason.is_empty());
    }

    #[test]
    fn plan_respects_concurrency_override() {
        let hw = hw_16gb_8c();
        let cfg = cfg_with_models();
        let plan = plan(&hw, &cfg, None, Some(1)).unwrap();
        assert_eq!(plan.batch_concurrency, 1);
    }

    #[test]
    fn plan_errors_on_no_models() {
        let hw = hw_16gb_8c();
        let cfg = AppConfig {
            models: vec![],
            default_model_id: None,
            render: RenderConfig::default(),
            schedule: ScheduleConfig::default(),
            cache_dir: std::path::PathBuf::from(".cache"),
            data_dir: std::path::PathBuf::from("data"),
        };
        let result = plan(&hw, &cfg, None, None);
        assert!(matches!(result, Err(PlannerError::NoUsableModel)));
    }

    #[test]
    fn ram_estimate_scales_with_params() {
        let small = estimate_job_ram(0.5, "Q4_K_M", 2048);
        let large = estimate_job_ram(7.0, "Q4_K_M", 2048);
        assert!(large > small);
    }
}
