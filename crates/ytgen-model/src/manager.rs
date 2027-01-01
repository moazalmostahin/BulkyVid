//! Model manager: resolve, download/verify, and instantiate a backend for a
//! configured model.

use crate::{download_model, ModelBackend, ModelError};
use std::path::PathBuf;
use ytgen_config::ModelConfig;

/// Manages the lifecycle of models: resolve source, download/verify,
/// instantiate a backend.
#[derive(Clone)]
pub struct ModelManager {
    pub cache_dir: PathBuf,
    pub llama_binary: Option<PathBuf>,
}

impl ModelManager {
    pub fn new(cache_dir: PathBuf, llama_binary: Option<PathBuf>) -> Self {
        Self {
            cache_dir,
            llama_binary,
        }
    }

    /// Resolve and prepare a model for inference. Downloads from remote if
    /// needed, verifies GGUF, and returns a backend + resolved metadata.
    pub async fn prepare(
        &self,
        model: &ModelConfig,
        token: Option<&str>,
    ) -> Result<PreparedModel, ModelError> {
        let path = download_model(&model.source, &self.cache_dir, token).await?;
        let threads = model.threads.clamp(1, 64);
        let ctx = model.context_len.clamp(256, 32768);

        let backend: Box<dyn ModelBackend> = match &self.llama_binary {
            Some(binary) => Box::new(crate::backend::LlamaCppCliBackend::new(
                binary.clone(),
                path.clone(),
                threads,
                ctx,
            )),
            None => Box::new(crate::backend::MockBackend::default()),
        };

        Ok(PreparedModel {
            id: model.id.clone(),
            path,
            backend,
            threads,
            context_len: ctx,
            quant: model.quant.clone(),
        })
    }
}

/// A model ready for inference.
pub struct PreparedModel {
    pub id: String,
    pub path: PathBuf,
    pub backend: Box<dyn ModelBackend>,
    pub threads: usize,
    pub context_len: usize,
    pub quant: String,
}
