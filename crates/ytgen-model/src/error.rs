//! Errors for the model layer.

use std::path::PathBuf;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum ModelError {
    #[error("I/O error: {0}")]
    Io(#[source] std::io::Error),
    #[error("HTTP client error: {0}")]
    Reqwest(#[source] reqwest::Error),
    #[error("HTTP download failed for {url}: status {status}")]
    DownloadHttp { url: String, status: u16 },
    #[error("file is not a valid GGUF: {path:?}")]
    NotAGguf { path: PathBuf },
    #[error("model file not found: {path:?}")]
    NotFound { path: PathBuf },
    #[error("invalid model source: {path:?}")]
    InvalidSource { path: PathBuf },
    #[error("required binary missing: {binary:?}")]
    BinaryMissing { binary: PathBuf },
    #[error("failed to spawn {cmd}: {source}")]
    Spawn { cmd: String, source: std::io::Error },
    #[error("inference failed on {backend}: {message}")]
    Inference { backend: String, message: String },
    #[error("serialization error: {0}")]
    Serde(#[source] serde_json::Error),
}
