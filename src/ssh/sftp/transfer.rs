//! SFTP 文件传输：分块流式上传/下载 + 进度/取消。

use russh_sftp::client::SftpSession;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::i18n::t;

use super::manager;

const CHUNK: usize = 64 * 1024;

pub(super) async fn upload(
    session: &SftpSession,
    local: &str,
    remote: &str,
    mut on_progress: impl FnMut(i32),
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
    let mut last_percent = -1;
    loop {
        if manager::is_cancelled() {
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
        let percent = percent(done, total);
        if percent != last_percent {
            last_percent = percent;
            on_progress(percent);
        }
    }
    target.close().await.map_err(|e| format!("{remote}: {e}"))?;
    on_progress(100);
    Ok(done)
}

pub(super) async fn download(
    session: &SftpSession,
    remote: &str,
    local: &str,
    mut on_progress: impl FnMut(i32),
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
    let mut last_percent = -1;
    loop {
        if manager::is_cancelled() {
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
        let percent = percent(done, total);
        if percent != last_percent {
            last_percent = percent;
            on_progress(percent);
        }
    }
    target.flush().await.map_err(|e| format!("{local}: {e}"))?;
    let _ = source.close().await;
    on_progress(100);
    Ok(done)
}

fn percent(done: u64, total: u64) -> i32 {
    done.min(total)
        .saturating_mul(100)
        .checked_div(total)
        .unwrap_or(0) as i32
}
