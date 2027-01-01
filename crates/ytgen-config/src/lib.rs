//! Application configuration.
//!
//! Configuration is loaded in priority order (lowest to highest):
//!   1. `config.toml` in the data directory
//!   2. Environment variables prefixed with `YTGEN_`
//!   3. Command-line flags (handled by the CLI crate)
//!
//! All public types are serializable with `serde` so they can round-trip through
//! TOML/JSON without the scheduler needing to know the details.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Errors raised while loading or validating configuration.
#[derive(Error, Debug)]
pub enum ConfigError {
    #[error("failed to read config file {0}: {1}")]
    Io(PathBuf, #[source] std::io::Error),
    #[error("failed to parse config file {0}: {1}")]
    Toml(PathBuf, #[source] toml::de::Error),
    #[error("invalid configuration: {0}")]
    Invalid(String),
    #[error("model source not found: {0}")]
    ModelNotFound(String),
}

/// Where a GGUF model comes from.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ModelSource {
    /// A file already on disk.
    Local { path: PathBuf },
    /// Download from a direct URL (Hugging Face resolve URL, Kaggle output, mirror, …).
    RemoteUrl { url: String, file: String },
    /// A Hugging Face repo: download `<repo>/resolve/main/<file>`.
    RemoteHf { repo: String, file: String, revision: Option<String> },
    /// A generic repo/file pair (e.g. Kaggle-hosted GGUF) resolved via a base URL.
    RemoteRepo { base_url: String, file: String },
}

/// Per-model settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelConfig {
    pub id: String,
    pub source: ModelSource,
    #[serde(default = "default_quant")]
    pub quant: String,
    #[serde(default = "default_context_len")]
    pub context_len: usize,
    #[serde(default = "default_threads")]
    pub threads: usize,
}

fn default_quant() -> String {
    "Q4_K_M".to_string()
}
fn default_context_len() -> usize {
    2048
}
fn default_threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 64)
}

/// Video rendering settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderConfig {
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default = "default_crf")]
    pub crf: u32,
    #[serde(default = "default_preset")]
    pub preset: String,
    #[serde(default = "default_audio_bitrate")]
    pub audio_bitrate: String,
}

fn default_width() -> u32 {
    1280
}
fn default_height() -> u32 {
    720
}
fn default_fps() -> u32 {
    30
}
fn default_crf() -> u32 {
    20
}
fn default_preset() -> String {
    "veryfast".to_string()
}
fn default_audio_bitrate() -> String {
    "128k".to_string()
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            width: default_width(),
            height: default_height(),
            fps: default_fps(),
            crf: default_crf(),
            preset: default_preset(),
            audio_bitrate: default_audio_bitrate(),
        }
    }
}

/// Bulk-scheduling settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleConfig {
    #[serde(default = "default_concurrency")]
    pub concurrency: usize,
    #[serde(default = "default_max_retries")]
    pub max_retries: u32,
    #[serde(default = "default_retry_delay_secs")]
    pub retry_delay_secs: u64,
}

fn default_concurrency() -> usize {
    2
}
fn default_max_retries() -> u32 {
    3
}
fn default_retry_delay_secs() -> u64 {
    10
}

impl Default for ScheduleConfig {
    fn default() -> Self {
        Self {
            concurrency: default_concurrency(),
            max_retries: default_max_retries(),
            retry_delay_secs: default_retry_delay_secs(),
        }
    }
}

/// Top-level application configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub models: Vec<ModelConfig>,
    #[serde(default)]
    pub default_model_id: Option<String>,
    #[serde(default)]
    pub render: RenderConfig,
    #[serde(default)]
    pub schedule: ScheduleConfig,
    /// Directory used for downloaded model cache and job state.
    #[serde(default = "default_cache_dir")]
    pub cache_dir: PathBuf,
    /// Directory used for rendered outputs and run state.
    #[serde(default = "default_data_dir")]
    pub data_dir: PathBuf,
}

fn default_cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from(".cache"))
        .join("ytgen")
}
fn default_data_dir() -> PathBuf {
    PathBuf::from("data")
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            models: Vec::new(),
            default_model_id: None,
            render: RenderConfig::default(),
            schedule: ScheduleConfig::default(),
            cache_dir: default_cache_dir(),
            data_dir: default_data_dir(),
        }
    }
}

impl AppConfig {
    /// Load configuration from `config.toml` inside `data_dir`, falling back to
    /// defaults if the file is absent.
    pub fn load(data_dir: &Path) -> Result<Self, ConfigError> {
        let path = data_dir.join("config.toml");
        if !path.exists() {
            tracing::info!(config_path = %path.display(), "no config file found, using defaults");
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(&path).map_err(|e| ConfigError::Io(path.clone(), e))?;
        let cfg: Self =
            toml::from_str(&text).map_err(|e| ConfigError::Toml(path.clone(), e))?;
        tracing::info!(config_path = %path.display(), "configuration loaded");
        Ok(cfg)
    }

    /// Save configuration to `config.toml` inside `data_dir`.
    pub fn save(&self, data_dir: &Path) -> Result<(), ConfigError> {
        std::fs::create_dir_all(data_dir).map_err(|e| ConfigError::Io(data_dir.to_path_buf(), e))?;
        let path = data_dir.join("config.toml");
        let text = toml::to_string_pretty(self).map_err(|e| ConfigError::Invalid(e.to_string()))?;
        std::fs::write(&path, text).map_err(|e| ConfigError::Io(path.clone(), e))?;
        Ok(())
    }

    /// Resolve a model config by id.
    pub fn model(&self, id: &str) -> Result<&ModelConfig, ConfigError> {
        self.models
            .iter()
            .find(|m| m.id == id)
            .ok_or_else(|| ConfigError::ModelNotFound(id.to_string()))
    }

    /// Resolve the default model, falling back to the first declared model.
    pub fn default_model(&self) -> Result<&ModelConfig, ConfigError> {
        if let Some(id) = &self.default_model_id {
            return self.model(id);
        }
        self.models
            .first()
            .ok_or_else(|| ConfigError::Invalid("no models configured".to_string()))
    }

    /// Apply environment overrides for any `YTGEN_*` prefixed variables.
    pub fn apply_env_overrides(&mut self) {
        for (key, value) in std::env::vars() {
            if let Some(rest) = key.strip_prefix("YTGEN_") {
                match rest {
                    "CACHE_DIR" => self.cache_dir = PathBuf::from(&value),
                    "DATA_DIR" => self.data_dir = PathBuf::from(&value),
                    "DEFAULT_MODEL" => self.default_model_id = Some(value),
                    "CONCURRENCY" => {
                        if let Ok(n) = value.parse::<usize>() {
                            self.schedule.concurrency = n;
                        }
                    }
                    "MAX_RETRIES" => {
                        if let Ok(n) = value.parse::<u32>() {
                            self.schedule.max_retries = n;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

/// A resolved, local path to a model that is ready for inference.
#[derive(Debug, Clone)]
pub struct ResolvedModel {
    pub id: String,
    pub path: PathBuf,
    pub source_kind: String,
    pub quant: String,
    pub context_len: usize,
    pub threads: usize,
}

/// A collection of configured models, keyed by id.
#[derive(Debug, Default, Clone)]
pub struct ModelCatalog {
    pub models: HashMap<String, ModelConfig>,
}

impl ModelCatalog {
    pub fn new(models: Vec<ModelConfig>) -> Self {
        let map = models.into_iter().map(|m| (m.id.clone(), m)).collect();
        Self { models: map }
    }
    pub fn get(&self, id: &str) -> Option<&ModelConfig> {
        self.models.get(id)
    }
}
