//! Pluggable inference backends.
//!
//! `ModelBackend` turns a prompt into generated text. Implementations must be
//! CPU-friendly; GPU offload, when available, is optional.

use crate::ModelError;
use std::process::Command;
use std::path::PathBuf;

/// Inference backend: turn a prompt into generated text.
pub trait ModelBackend: Send + Sync {
    fn name(&self) -> &str;
    /// Generate text from a prompt. CPU execution only by default.
    fn generate(&self, prompt: &str) -> Result<String, ModelError>;
}

/// llama.cpp CPU backend driven by the `llama-cli` binary (quantized GGUF,
/// `-ngl 0` to force CPU offload). This keeps the Rust crate free of C
/// compilation while still using battle-tested CPU inference.
pub struct LlamaCppCliBackend {
    pub binary: PathBuf,
    pub model_path: PathBuf,
    pub threads: usize,
    pub context_len: usize,
}

impl LlamaCppCliBackend {
    pub fn new(binary: PathBuf, model_path: PathBuf, threads: usize, context_len: usize) -> Self {
        Self {
            binary,
            model_path,
            threads,
            context_len,
        }
    }
}

impl ModelBackend for LlamaCppCliBackend {
    fn name(&self) -> &str {
        "llama.cpp-cli (CPU)"
    }

    fn generate(&self, prompt: &str) -> Result<String, ModelError> {
        // Sanity-check that the binary exists before spawning.
        if !std::path::Path::new(&self.binary).exists() {
            return Err(ModelError::BinaryMissing {
                binary: self.binary.clone(),
            });
        }
        let output = Command::new(&self.binary)
            .arg("-m")
            .arg(&self.model_path)
            .arg("-p")
            .arg(prompt)
            .arg("-n")
            .arg("768")
            .arg("-t")
            .arg(self.threads.to_string())
            .arg("-c")
            .arg(self.context_len.to_string())
            .arg("--ngl")
            .arg("0")
            .arg("--temp")
            .arg("0.7")
            .arg("--repeat-penalty")
            .arg("1.1")
            .output()
            .map_err(|e| ModelError::Spawn {
                cmd: "llama-cli".into(),
                source: e,
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(ModelError::Inference {
                backend: self.name().into(),
                message: format!("llama-cli exited {}: {}", output.status, stderr.trim()),
            });
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let text = strip_prompt_echo(prompt, &stdout);
        Ok(text.trim().to_string())
    }
}

/// Mock backend for tests and dry runs: returns a deterministic script JSON
/// without touching a model binary.
#[derive(Default)]
pub struct MockBackend;

impl ModelBackend for MockBackend {
    fn name(&self) -> &str {
        "mock (offline test)"
    }

    fn generate(&self, _prompt: &str) -> Result<String, ModelError> {
        Ok(r#"{"title":"Sample Video","scenes":[{"kind":"title_card","content":"Welcome","duration_sec":5,"metadata":{"subtext":"A demo"}},{"kind":"narration","content":"This is a generated narration.","duration_sec":8,"metadata":{}},{"kind":"title_card","content":"Thanks for watching","duration_sec":4,"metadata":{}}]}"#.into())
    }
}

/// Strip the echoed prompt from llama-cli stdout so only generated text remains.
fn strip_prompt_echo(prompt: &str, stdout: &str) -> String {
    if let Some(pos) = stdout.find(prompt) {
        return stdout[pos + prompt.len()..].trim_start().to_string();
    }
    // Fallback: return trimmed stdout.
    stdout.trim().to_string()
}
