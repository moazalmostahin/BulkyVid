//! Hardware detection: RAM, CPU cores, and optional GPU presence.
//!
//! The scheduler uses this to size the model, thread pool, and batch
//! concurrency without assuming any GPU is available.

use sysinfo::System;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum HardwareError {
    #[error("failed to query system information: {0}")]
    Sysinfo(String),
}

/// Detected hardware capabilities.
#[derive(Debug, Clone)]
pub struct HardwareInfo {
    pub total_ram_gb: f64,
    pub available_ram_gb: f64,
    pub physical_cores: usize,
    pub logical_cores: usize,
    /// `true` if sysinfo reports a GPU or common GPU drivers are present.
    /// Treated as optional acceleration only; never required.
    pub has_gpu: bool,
    pub cpu_brand: String,
}

/// Detect the local machine's hardware.
pub fn detect_hardware() -> Result<HardwareInfo, HardwareError> {
    let mut sys = System::new_all();
    sys.refresh_all();

    let total_ram_gb = sys.total_memory() as f64 / (1024.0 * 1024.0 * 1024.0);
    let available_ram_gb = sys.available_memory() as f64 / (1024.0 * 1024.0 * 1024.0);
    let physical_cores = sys.physical_core_count().unwrap_or(1).max(1);
    let logical_cores = sys.cpus().len().max(physical_cores);
    let cpu_brand = sys
        .cpus()
        .first()
        .map(|c| c.brand().to_string())
        .unwrap_or_else(|| "unknown CPU".to_string());

    // Heuristic GPU detection: look for known GPU vendor strings in CPU brand
    // or common driver paths. This is intentionally conservative; a false
    // negative just means we stay on CPU.
    let has_gpu = detect_gpu_heuristic(&sys, &cpu_brand);

    tracing::info!(
        "hardware detected: {:.1} GB RAM ({:.1} available), {} physical / {} logical cores, gpu={}, cpu={}",
        total_ram_gb,
        available_ram_gb,
        physical_cores,
        logical_cores,
        has_gpu,
        cpu_brand
    );

    Ok(HardwareInfo {
        total_ram_gb,
        available_ram_gb,
        physical_cores,
        logical_cores,
        has_gpu,
        cpu_brand,
    })
}

/// Conservative GPU heuristic: never assume acceleration. Returns true only
/// when there is a plausible GPU signal so we *may* use it as optional offload.
fn detect_gpu_heuristic(_sys: &System, cpu_brand: &str) -> bool {
    // If the CPU brand is an iGPU-heavy APU or we can see NVIDIA/AMD/Intel GPU
    // hints, flag it. sysinfo doesn't expose GPUs directly on all platforms, so
    // we also check common driver/library presence on Linux/Windows.
    let brand_lower = cpu_brand.to_lowercase();
    if brand_lower.contains("nvidia")
        || brand_lower.contains("amd")
        || brand_lower.contains("radeon")
        || brand_lower.contains("arc")
        || brand_lower.contains("iris")
    {
        return true;
    }
    // Check for common GPU driver shared libraries / binaries.
    let hints = [
        "/usr/lib/x86_64-linux-gnu/libnvidia-ml.so",
        "/usr/lib/x86_64-linux-gnu/libamdhip64.so",
        "C:\\Windows\\System32\\nvcuda.dll",
    ];
    hints.iter().any(|p| std::path::Path::new(p).exists())
}

impl Default for HardwareInfo {
    fn default() -> Self {
        Self {
            total_ram_gb: 8.0,
            available_ram_gb: 4.0,
            physical_cores: 4,
            logical_cores: 8,
            has_gpu: false,
            cpu_brand: "unknown".to_string(),
        }
    }
}
