//! Text-to-speech abstraction.
//!
//! Real TTS (Piper, Edge, SAPI) can be plugged in here. `MockTts` generates
//! silence via FFmpeg so the pipeline works end-to-end without any TTS service.

use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Error, Debug)]
pub enum TtsError {
    #[error("I/O error: {0}")]
    Io(#[source] std::io::Error),
    #[error("FFmpeg synthesis failed: {0}")]
    Synthesis(String),
    #[error("FFmpeg not found")]
    FfmpegNotFound,
}

/// A TTS backend: synthesize `text` into a WAV file, returning its duration.
pub trait TtsBackend: Send + Sync {
    fn name(&self) -> &str;
    fn synthesize(&self, text: &str, voice: Option<&str>, output: &Path) -> Result<f64, TtsError>;
}

/// Mock TTS: produce a silent WAV of an estimated duration based on text length
/// (avg ~150 words/minute). No external TTS dependency required.
#[derive(Default)]
pub struct MockTts;

impl MockTts {
    pub fn new() -> Self {
        Self
    }

    fn estimate_duration(&self, text: &str) -> f64 {
        let words = text.split_whitespace().count().max(1);
        let words_per_minute = 150.0;
        let dur = (words as f64 / words_per_minute) * 60.0;
        dur.clamp(1.0, 60.0)
    }
}

impl TtsBackend for MockTts {
    fn name(&self) -> &str {
        "mock (silence via ffmpeg)"
    }

    fn synthesize(&self, text: &str, _voice: Option<&str>, output: &Path) -> Result<f64, TtsError> {
        let ffmpeg = std::env::var("FFMPEG_BIN").unwrap_or_else(|_| "ffmpeg".to_string());
        if !std::path::Path::new(&ffmpeg).exists() && ffmpeg == "ffmpeg" {
            // ffmpeg might be on PATH; check via which-like spawn below.
        }
        let duration = self.estimate_duration(text);
        let status = std::process::Command::new(&ffmpeg)
            .arg("-y")
            .arg("-v")
            .arg("error")
            .arg("-f")
            .arg("lavfi")
            .arg("-i")
            .arg("anullsrc=channel_layout=mono:sample_rate=44100")
            .arg("-t")
            .arg(duration.to_string())
            .arg("-ar")
            .arg("44100")
            .arg("-ac")
            .arg("1")
            .arg("-c:a")
            .arg("pcm_s16le")
            .arg(output)
            .status()
            .map_err(|e| TtsError::Io(e.into()))?;
        if !status.success() {
            return Err(TtsError::Synthesis(format!("exit {}", status)));
        }
        Ok(duration)
    }
}

/// Placeholder for a real Piper (offline neural TTS) backend. Implement
/// `TtsBackend` by shelling out to the `piper` binary.
pub struct PiperTts {
    pub binary: PathBuf,
    pub model: PathBuf,
}

impl TtsBackend for PiperTts {
    fn name(&self) -> &str {
        "piper (offline)"
    }

    fn synthesize(&self, text: &str, voice: Option<&str>, output: &Path) -> Result<f64, TtsError> {
        let _ = voice;
        // Write text to a temp file or pipe via stdin; piper supports -f file or stdin.
        let status = std::process::Command::new(&self.binary)
            .arg("-m")
            .arg(&self.model)
            .arg("-f")
            .arg("-")
            .arg("-o")
            .arg(output)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                if let Some(mut stdin) = child.stdin.take() {
                    stdin.write_all(text.as_bytes())?;
                }
                child.wait().map_err(|e| e.into())
            })
            .map_err(|e| TtsError::Io(e.into()))?;
        if !status.success() {
            return Err(TtsError::Synthesis(format!("piper exit {}", status)));
        }
        // Piper emits the actual audio; estimate duration from file not done here.
        Ok(5.0)
    }
}
