//! SFTP 文件传输：单文件分块流式 + 目录递归；进度/取消。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use russh_sftp::client::SftpSession;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::i18n::t;

use super::util::join_remote;

const CHUNK: usize = 64 * 1024;

/// 上传一个本地文件或目录到远端完整路径。
pub(super) async fn upload_entry(
    session: &SftpSession,
    local: &str,
    remote: &str,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(i32),
) -> Result<u64, String> {
    let metadata = tokio::fs::metadata(local)
        .await
        .map_err(|e| format!("{local}: {e}"))?;
    if !metadata.is_dir() {
        let total = metadata.len();
        let done = upload_file(session, local, remote, cancel, &mut |done, total_file| {
            on_progress(percent(done, total_file));
        })
        .await?;
        let _ = total;
        on_progress(100);
        return Ok(done);
    }
    let total = local_tree_size(local)?;
    ensure_remote_dir(session, remote).await?;
    let mut done = 0u64;
    let mut stack = vec![(PathBuf::from(local), remote.to_string())];
    while let Some((local_dir, remote_dir)) = stack.pop() {
        let mut children = Vec::new();
        for entry in
            std::fs::read_dir(&local_dir).map_err(|e| format!("{}: {e}", local_dir.display()))?
        {
            let entry = entry.map_err(|e| format!("{}: {e}", local_dir.display()))?;
            let file_type = entry
                .file_type()
                .map_err(|e| format!("{}: {e}", entry.path().display()))?;
            let name = entry.file_name().to_string_lossy().to_string();
            if name.is_empty() {
                continue;
            }
            children.push((entry.path(), file_type.is_dir(), name));
        }
        for (path, is_dir, name) in children {
            if cancel.load(Ordering::Relaxed) {
                return Err(t("Cancelled"));
            }
            let remote_child = join_remote(&remote_dir, &name);
            if is_dir {
                ensure_remote_dir(session, &remote_child).await?;
                stack.push((path, remote_child));
            } else {
                let base = done;
                let uploaded = upload_file(
                    session,
                    &path.to_string_lossy(),
                    &remote_child,
                    cancel,
                    &mut |file_done, _| on_progress(percent(base + file_done, total)),
                )
                .await?;
                done += uploaded;
                on_progress(percent(done, total));
            }
        }
    }
    on_progress(100);
    Ok(done)
}

/// 下载一个远端文件或目录到本地完整路径。
pub(super) async fn download_entry(
    session: &SftpSession,
    remote: &str,
    local: &str,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(i32),
) -> Result<u64, String> {
    let metadata = session
        .metadata(remote)
        .await
        .map_err(|e| format!("{remote}: {e}"))?;
    if !metadata.is_dir() {
        let total = metadata.len();
        let local_path = PathBuf::from(local);
        if let Some(parent) = local_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let done = download_file(session, remote, local, cancel, &mut |done, _| {
            on_progress(percent(done, total));
        })
        .await?;
        on_progress(100);
        return Ok(done);
    }
    let total = remote_tree_size(session, remote).await?;
    std::fs::create_dir_all(local).map_err(|e| format!("{local}: {e}"))?;
    let mut done = 0u64;
    let mut stack = vec![(remote.to_string(), PathBuf::from(local))];
    while let Some((remote_dir, local_dir)) = stack.pop() {
        let mut children = Vec::new();
        let entries = session
            .read_dir(remote_dir.as_str())
            .await
            .map_err(|e| format!("{remote_dir}: {e}"))?;
        for entry in entries {
            let is_dir = entry.metadata().is_dir();
            let name = entry.file_name();
            if !name.is_empty() {
                children.push((name, is_dir));
            }
        }
        for (name, is_dir) in children {
            if cancel.load(Ordering::Relaxed) {
                return Err(t("Cancelled"));
            }
            let remote_child = join_remote(&remote_dir, &name);
            let local_child = local_dir.join(&name);
            if is_dir {
                std::fs::create_dir_all(&local_child)
                    .map_err(|e| format!("{}: {e}", local_child.display()))?;
                stack.push((remote_child, local_child));
            } else {
                let base = done;
                let downloaded = download_file(
                    session,
                    &remote_child,
                    &local_child.to_string_lossy(),
                    cancel,
                    &mut |file_done, _| on_progress(percent(base + file_done, total)),
                )
                .await?;
                done += downloaded;
                on_progress(percent(done, total));
            }
        }
    }
    on_progress(100);
    Ok(done)
}

async fn upload_file(
    session: &SftpSession,
    local: &str,
    remote: &str,
    cancel: &AtomicBool,
    on_bytes: &mut dyn FnMut(u64, u64),
) -> Result<u64, String> {
    let mut source = tokio::fs::File::open(local)
        .await
        .map_err(|e| format!("{local}: {e}"))?;
    let total = source
        .metadata()
        .await
        .map_err(|e| format!("{local}: {e}"))?
        .len();
    let mut target = session
        .create(remote)
        .await
        .map_err(|e| format!("{remote}: {e}"))?;
    let mut buffer = vec![0u8; CHUNK];
    let mut done = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = target.close().await;
            let _ = session.remove_file(remote).await;
            return Err(t("Cancelled"));
        }
        let read = source
            .read(&mut buffer)
            .await
            .map_err(|e| format!("{local}: {e}"))?;
        if read == 0 {
            break;
        }
        target
            .write_all(&buffer[..read])
            .await
            .map_err(|e| format!("{remote}: {e}"))?;
        done += read as u64;
        on_bytes(done, total);
    }
    target.close().await.map_err(|e| format!("{remote}: {e}"))?;
    on_bytes(done, total);
    Ok(done)
}

async fn download_file(
    session: &SftpSession,
    remote: &str,
    local: &str,
    cancel: &AtomicBool,
    on_bytes: &mut dyn FnMut(u64, u64),
) -> Result<u64, String> {
    let total = session
        .metadata(remote)
        .await
        .map_err(|e| format!("{remote}: {e}"))?
        .len();
    let mut source = session
        .open(remote)
        .await
        .map_err(|e| format!("{remote}: {e}"))?;
    let mut target = tokio::fs::File::create(local)
        .await
        .map_err(|e| format!("{local}: {e}"))?;
    let mut buffer = vec![0u8; CHUNK];
    let mut done = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            drop(target);
            let _ = std::fs::remove_file(local);
            let _ = source.close().await;
            return Err(t("Cancelled"));
        }
        let read = source
            .read(&mut buffer)
            .await
            .map_err(|e| format!("{remote}: {e}"))?;
        if read == 0 {
            break;
        }
        target
            .write_all(&buffer[..read])
            .await
            .map_err(|e| format!("{local}: {e}"))?;
        done += read as u64;
        on_bytes(done, total);
    }
    target.flush().await.map_err(|e| format!("{local}: {e}"))?;
    let _ = source.close().await;
    on_bytes(done, total);
    Ok(done)
}

async fn ensure_remote_dir(session: &SftpSession, path: &str) -> Result<(), String> {
    if let Ok(metadata) = session.metadata(path).await {
        if metadata.is_dir() {
            return Ok(());
        }
    }
    if let Err(error) = session.create_dir(path).await {
        if let Ok(metadata) = session.metadata(path).await {
            if metadata.is_dir() {
                return Ok(());
            }
        }
        return Err(format!("{path}: {error}"));
    }
    Ok(())
}

async fn remote_tree_size(session: &SftpSession, root: &str) -> Result<u64, String> {
    let mut total = 0u64;
    let mut stack = vec![root.to_string()];
    while let Some(directory) = stack.pop() {
        let entries = session
            .read_dir(directory.as_str())
            .await
            .map_err(|e| format!("{directory}: {e}"))?;
        for entry in entries {
            let metadata = entry.metadata();
            if metadata.is_dir() {
                stack.push(join_remote(&directory, &entry.file_name()));
            } else {
                total = total.saturating_add(metadata.len());
            }
        }
    }
    Ok(total)
}

fn local_tree_size(root: &str) -> Result<u64, String> {
    let mut total = 0u64;
    let mut stack = vec![PathBuf::from(root)];
    while let Some(directory) = stack.pop() {
        for entry in
            std::fs::read_dir(&directory).map_err(|e| format!("{}: {e}", directory.display()))?
        {
            let entry = entry.map_err(|e| format!("{}: {e}", directory.display()))?;
            let path = entry.path();
            let file_type = entry
                .file_type()
                .map_err(|e| format!("{}: {e}", Path::new(&path).display()))?;
            if file_type.is_dir() {
                stack.push(path);
            } else {
                let len = entry
                    .metadata()
                    .map_err(|e| format!("{}: {e}", path.display()))?
                    .len();
                total = total.saturating_add(len);
            }
        }
    }
    Ok(total)
}

fn percent(done: u64, total: u64) -> i32 {
    done.min(total)
        .saturating_mul(100)
        .checked_div(total)
        .unwrap_or(100) as i32
}
