//! Model downloading, caching, and GGUF verification.
//!
//! Sources: local file, direct URL, Hugging Face `resolve` URL, or a generic
//! base URL + file name (Kaggle mirrors, self-hosted, …). Authentication is a
//! bearer token read from an environment variable by the caller.

use crate::ModelError;
use futures_util::stream::StreamExt;
use tracing::info;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::path::PathBuf;
use tokio::fs;
use tokio::io::AsyncWriteExt;
use ytgen_config::ModelSource;

/// GGUF magic number: the first 4 bytes of a valid GGUF file are "GGUF".
const GGUF_MAGIC: [u8; 4] = *b"GGUF";

/// Download a model from any source into the cache dir, verify it is a real
/// GGUF, and return the local path. Existing valid files are reused.
pub async fn download_model(
    source: &ModelSource,
    cache_dir: &Path,
    token: Option<&str>,
) -> Result<PathBuf, ModelError> {
    fs::create_dir_all(cache_dir).await.map_err(ModelError::Io)?;
    let (url, file) = resolve_model_url(source)?;
    let dest = cache_dir.join(&file);
    let part = dest.with_extension("gguf.part");

    // Reuse an already-valid cached model.
    if dest.exists() && verify_gguf(&dest).await? {
        info!(path = %dest.display(), "using cached model");
        return Ok(dest);
    }

    // Local file source: copy directly, no HTTP needed.
    if matches!(source, ModelSource::Local { .. }) {
        tokio::fs::copy(&url, &part).await.map_err(ModelError::Io)?;
        if !verify_gguf(&part).await? {
            let _ = fs::remove_file(&part).await;
            return Err(ModelError::NotAGguf { path: part });
        }
        fs::rename(&part, &dest).await.map_err(ModelError::Io)?;
        info!(path = %dest.display(), "local model copied and verified");
        return Ok(dest);
    }

    // Remote source: download via HTTP.
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(ModelError::Reqwest)?;

    let mut req = client.get(&url);
    if let Some(t) = token.filter(|t| !t.is_empty()) {
        req = req.bearer_auth(t);
    }
    let resp = req.send().await.map_err(ModelError::Reqwest)?;
    if !resp.status().is_success() {
        return Err(ModelError::DownloadHttp {
            url,
            status: resp.status().as_u16(),
        });
    }

    let mut file = fs::File::create(&part).await.map_err(ModelError::Io)?;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(ModelError::Reqwest)?;
        file.write_all(&chunk).await.map_err(ModelError::Io)?;
    }
    file.flush().await.map_err(ModelError::Io)?;
    drop(file);

    // Verify GGUF magic before committing.
    if !verify_gguf(&part).await? {
        let _ = fs::remove_file(&part).await;
        return Err(ModelError::NotAGguf { path: part });
    }

    fs::rename(&part, &dest).await.map_err(ModelError::Io)?;
    info!(path = %dest.display(), size = %dest.metadata().map(|m| m.len()).unwrap_or(0), "model downloaded and verified");
    Ok(dest)
}

/// Resolve a `ModelSource` into a direct download URL and destination file name.
pub fn resolve_model_url(source: &ModelSource) -> Result<(String, String), ModelError> {
    match source {
        ModelSource::Local { path } => {
            if !path.exists() {
                return Err(ModelError::NotFound {
                    path: path.clone(),
                });
            }
            let file = path
                .file_name()
                .ok_or_else(|| ModelError::InvalidSource {
                    path: path.clone(),
                })?
                .to_string_lossy()
                .into_owned();
            Ok((path.to_string_lossy().into_owned(), file))
        }
        ModelSource::RemoteUrl { url, file } => Ok((url.clone(), file.clone())),
        ModelSource::RemoteHf { repo, file, revision } => {
            let rev = revision.as_deref().unwrap_or("main");
            let url = format!("https://huggingface.co/{repo}/resolve/{rev}/{file}");
            Ok((url, file.clone()))
        }
        ModelSource::RemoteRepo { base_url, file } => {
            let url = format!("{}/{}", base_url.trim_end_matches('/'), file);
            Ok((url, file.clone()))
        }
    }
}

/// Verify that a file begins with the GGUF magic bytes.
pub async fn verify_gguf(path: &Path) -> Result<bool, ModelError> {
    let metadata = fs::metadata(path).await.map_err(ModelError::Io)?;
    if metadata.len() < 4 {
        return Ok(false);
    }
    let mut f = fs::File::open(path).await.map_err(ModelError::Io)?;
    let mut buf = [0u8; 4];
    tokio::io::AsyncReadExt::read_exact(&mut f, &mut buf).await.map_err(ModelError::Io)?;
    Ok(buf == GGUF_MAGIC)
}

/// Compute SHA-256 of a file (for manifest/cache integrity records).
pub async fn sha256_file(path: &Path) -> Result<String, ModelError> {
    use tokio::io::AsyncReadExt;
    let mut f = fs::File::open(path).await.map_err(ModelError::Io)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = f.read(&mut buf).await.map_err(ModelError::Io)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}
