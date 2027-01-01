//! `ytgen` — bulk, CPU-only YouTube video generator.
//!
//! Usage:
//!   ytgen --manifest examples/manifest.toml
//!   ytgen --manifest examples/manifest.toml --concurrency 2 --model qwen-7b
//!
//! See README.md for full setup and model-download instructions.

use clap::Parser;
use std::path::{Path, PathBuf};
use tracing::info;
use tracing_subscriber::{EnvFilter, FmtSubscriber};
use ytgen_config::AppConfig;
use ytgen_hw::detect_hardware;
use ytgen_model::ModelManager;
use ytgen_planner::{plan, ResourcePlan};
use std::sync::Arc;
use ytgen_render::{FfmpegRenderer, Renderer};
use ytgen_schedule::{Manifest, Scheduler};

#[derive(Parser, Debug)]
#[command(author, version, about = "CPU-only bulk YouTube video generator using GGUF models")]
struct Cli {
    /// Path to manifest (JSON or TOML).
    #[arg(long, value_name = "FILE")]
    manifest: Option<PathBuf>,

    /// Path to config.toml (default: <data-dir>/config.toml).
    #[arg(long, value_name = "FILE")]
    config: Option<PathBuf>,

    /// Data directory for outputs, config, and run state.
    #[arg(long, default_value = "data")]
    data_dir: PathBuf,

    /// Model cache directory.
    #[arg(long)]
    cache_dir: Option<PathBuf>,

    /// llama.cpp `llama-cli` binary path (required for real inference; omitted => mock backend).
    #[arg(long)]
    llama_binary: Option<PathBuf>,

    /// FFmpeg binary path (default: ffmpeg on PATH).
    #[arg(long, default_value = "ffmpeg")]
    ffmpeg: PathBuf,

    /// Force a specific model id (overrides config default).
    #[arg(long)]
    model: Option<String>,

    /// Max concurrent jobs (overrides config).
    #[arg(long)]
    concurrency: Option<usize>,

    /// Max retries per job (overrides config).
    #[arg(long)]
    max_retries: Option<u32>,

    /// List configured models and exit.
    #[arg(long)]
    list_models: bool,

    /// Download + verify a model and exit (--model-source url|hf|repo required).
    #[arg(long)]
    download_model: Option<String>,

    /// Model source kind for --download-model: url, hf, or repo.
    #[arg(long, value_enum, default_value = "url")]
    model_source: ModelSourceKind,

    /// Direct URL for --download-model.
    #[arg(long)]
    model_url: Option<String>,

    /// File name for --download-model.
    #[arg(long)]
    model_file: Option<String>,

    /// Hugging Face repo for --download-model (owner/name).
    #[arg(long)]
    model_repo: Option<String>,

    /// Base URL for --download-model repo source.
    #[arg(long)]
    model_base_url: Option<String>,

    /// Revision/branch for HF source.
    #[arg(long, default_value = "main")]
    model_revision: String,
}

#[derive(clap::ValueEnum, Clone, Debug)]
enum ModelSourceKind {
    Url,
    Hf,
    Repo,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    let subscriber = FmtSubscriber::builder()
        .with_env_filter(EnvFilter::from_default_env())
        .finish();
    tracing::subscriber::set_global_default(subscriber)?;

    // Load configuration.
    let data_dir = cli.data_dir.clone();
    let mut config = AppConfig::load(&data_dir)?;
    if let Some(cache_dir) = &cli.cache_dir {
        config.cache_dir = cache_dir.clone();
    }
    config.apply_env_overrides();
    if let Some(path) = &cli.config {
        config = AppConfig::load(path)?;
    }

    // Hardware detection + auto-configuration.
    let hw = detect_hardware()?;
    let model_override = cli.model.as_deref();
    let plan: ResourcePlan = plan(&hw, &config, model_override, cli.concurrency)?;
    info!("plan: {}", plan.reason);

    // Model manager.
    let cache_dir = config.cache_dir.clone();
    let mut manager = ModelManager::new(cache_dir, cli.llama_binary.clone());

    // Handle one-off model download.
    if let Some(id) = &cli.download_model {
        return download_one_off(&cli, &mut manager, id).await;
    }

    if cli.list_models {
        for m in &config.models {
            println!(
                "{} | {} | source={:?}",
                m.id, m.quant, m.source
            );
        }
        return Ok(());
    }

    // Load manifest.
    let manifest_path = cli
        .manifest
        .ok_or_else(|| anyhow::anyhow!("--manifest is required"))?;
    let manifest = load_manifest(&manifest_path)?;
    info!("manifest loaded: {} videos", manifest.videos.len());

    // Renderer (trait object so it can cross spawn_blocking boundaries).
    let renderer: Arc<dyn Renderer + Send + Sync> = Arc::new(FfmpegRenderer {
        ffmpeg: cli.ffmpeg.clone(),
        width: config.render.width,
        height: config.render.height,
        fps: config.render.fps,
        crf: config.render.crf,
        preset: config.render.preset.clone(),
    });

    // Scheduler.
    let mut scheduler = Scheduler::new(
        data_dir.clone(),
        plan.batch_concurrency,
        cli.max_retries.unwrap_or(config.schedule.max_retries),
        config.schedule.retry_delay_secs,
    );
    let _rx = scheduler.subscribe();

    // Plan the model path for this run (resolve/download once).
    let default_model = config.default_model()?;
    let _model_id = model_override.unwrap_or(default_model.id.as_str());

    let results = scheduler.run(&manifest, &manager, &renderer, None).await?;

    let succeeded = results.iter().filter(|r| matches!(r.status, ytgen_schedule::JobStatus::Completed {..})).count();
    let failed = results.len() - succeeded;
    info!("bulk run complete: {} succeeded, {} failed", succeeded, failed);

    for r in &results {
        println!(
            "[{}] {} -> {}",
            r.job_id,
            r.topic,
            match &r.status {
                ytgen_schedule::JobStatus::Completed { .. } => format!("OK ({:?})", r.output_path),
                ytgen_schedule::JobStatus::Failed { error, .. } => format!("FAIL: {}", error),
                other => format!("{:?}", other),
            }
        );
    }

    if failed > 0 {
        std::process::exit(1);
    }
    Ok(())
}

async fn download_one_off(
    cli: &Cli,
    manager: &mut ModelManager,
    _id: &str,
) -> anyhow::Result<()> {
    use ytgen_config::ModelSource;
    use ytgen_model::download_model;

    let token = std::env::var("HF_TOKEN").ok();
    let source = match cli.model_source {
        ModelSourceKind::Url => {
            let url = cli.model_url.as_deref().ok_or_else(|| anyhow::anyhow!("--model-url required for url source"))?;
            let file = cli.model_file.as_deref().ok_or_else(|| anyhow::anyhow!("--model-file required"))?;
            ModelSource::RemoteUrl { url: url.to_string(), file: file.to_string() }
        }
        ModelSourceKind::Hf => {
            let repo = cli.model_repo.as_deref().ok_or_else(|| anyhow::anyhow!("--model-repo required for hf source"))?;
            let file = cli.model_file.as_deref().ok_or_else(|| anyhow::anyhow!("--model-file required"))?;
            ModelSource::RemoteHf { repo: repo.to_string(), file: file.to_string(), revision: Some(cli.model_revision.clone()) }
        }
        ModelSourceKind::Repo => {
            let base = cli.model_base_url.as_deref().ok_or_else(|| anyhow::anyhow!("--model-base-url required for repo source"))?;
            let file = cli.model_file.as_deref().ok_or_else(|| anyhow::anyhow!("--model-file required"))?;
            ModelSource::RemoteRepo { base_url: base.to_string(), file: file.to_string() }
        }
    };

    let path = download_model(&source, &manager.cache_dir, token.as_deref()).await?;
    println!("model ready: {}", path.display());
    Ok(())
}

/// Load a manifest from JSON or TOML based on extension.
fn load_manifest(path: &Path) -> anyhow::Result<Manifest> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let text = std::fs::read_to_string(path)
        .map_err(|e| anyhow::anyhow!("failed to read manifest {}: {}", path.display(), e))?;
    let manifest = match ext {
        "json" => Manifest::load_json(&text).map_err(|e| anyhow::anyhow!("invalid JSON manifest: {}", e))?,
        "toml" => Manifest::load_toml(&text).map_err(|e| anyhow::anyhow!("invalid TOML manifest: {}", e))?,
        _ => {
            // Try TOML then JSON.
            if let Ok(m) = Manifest::load_toml(&text) {
                m
            } else {
                Manifest::load_json(&text).map_err(|e| anyhow::anyhow!("unrecognized manifest format; tried TOML and JSON: {}", e))?
            }
        }
    };
    Ok(manifest)
}

