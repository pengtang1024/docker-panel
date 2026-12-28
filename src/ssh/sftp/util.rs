//! SFTP 路径辅助函数。

use crate::i18n::t;
use std::path::PathBuf;

pub(super) fn join_remote(base: &str, name: &str) -> String {
    if name.starts_with('/') {
        return name.to_string();
    }
    if base == "/" {
        format!("/{name}")
    } else {
        format!("{}/{}", base.trim_end_matches('/'), name)
    }
}

pub(super) fn parent_remote(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(index) => trimmed[..index].to_string(),
    }
}

pub(super) fn local_destination(local_dir: &str, name: &str) -> Result<String, String> {
    if local_dir.is_empty() {
        return Err(t("Enter a local path first"));
    }
    let base = PathBuf::from(local_dir);
    if base.exists() && !base.is_dir() {
        return Err(t("Local path must be a directory"));
    }
    if !base.exists() {
        std::fs::create_dir_all(&base).map_err(|e| format!("{local_dir}: {e}"))?;
    }
    Ok(base.join(name).to_string_lossy().to_string())
}
