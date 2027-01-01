//! Bulk manifest: a list of video specifications (JSON or TOML).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// One video to produce.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoSpec {
    pub topic: String,
    #[serde(default = "default_duration_sec")]
    pub duration_sec: f64,
    /// Model id (local path or configured id) to use for script generation.
    #[serde(default)]
    pub model_id: Option<String>,
    #[serde(default)]
    pub voice: Option<String>,
    /// Output directory; defaults to `output/`.
    #[serde(default)]
    pub output: Option<PathBuf>,
}

fn default_duration_sec() -> f64 {
    60.0
}

/// The top-level manifest file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub videos: Vec<VideoSpec>,
}

impl Manifest {
    pub fn load_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }
    pub fn load_toml(text: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(text)
    }
}
