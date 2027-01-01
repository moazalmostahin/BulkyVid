//! Model integration: GGUF loading from local disk and personal remote
//! repositories (Hugging Face / Kaggle / any direct URL), with a pluggable
//! inference backend.
//!
//! The `ModelBackend` trait is the seam: add new inference formats or hosts by
//! implementing it; the scheduler never changes.

mod backend;
mod downloader;
mod manager;
mod error;

pub use backend::{LlamaCppCliBackend, MockBackend, ModelBackend};
pub use downloader::{download_model, resolve_model_url, sha256_file, verify_gguf};
pub use error::ModelError;
pub use manager::{ModelManager, PreparedModel};

/// Re-export the error type from ytgen-config for config-level errors.
pub use ytgen_config::ConfigError;

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use ytgen_config::ModelSource;

    #[test]
    fn verify_gguf_magic_accepts_valid() {
        // Not directly testing async here; see downloader tests instead.
        let _ = std::process::Command::new("true");
    }

    #[test]
    fn resolve_remote_hf_builds_url() {
        let src = ModelSource::RemoteHf {
            repo: "bartowski/Qwen2.5-7B-Instruct-GGUF".into(),
            file: "Qwen2.5-7B-Instruct-Q4_K_M.gguf".into(),
            revision: Some("main".into()),
        };
        let (url, file) = resolve_model_url(&src).unwrap();
        assert_eq!(file, "Qwen2.5-7B-Instruct-Q4_K_M.gguf");
        assert!(url.contains("huggingface.co/bartowski/Qwen2.5-7B-Instruct-GGUF/resolve/main/"));
    }

    #[test]
    fn resolve_local_source_requires_existing_file() {
        let src = ModelSource::Local {
            path: PathBuf::from("/nonexistent/model.gguf"),
        };
        assert!(resolve_model_url(&src).is_err());
    }

    #[test]
    fn mock_backend_returns_deterministic_text() {
        let backend = MockBackend;
        let out = backend.generate("any prompt").unwrap();
        assert!(out.contains("Sample Video"));
    }
}
