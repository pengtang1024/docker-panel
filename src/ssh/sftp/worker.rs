//! SFTP 后台 worker：串行执行连接/浏览/传输/文件操作。

use std::sync::mpsc::Receiver;
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::runtime::Runtime;

use crate::hosts::HostConfig;
use crate::i18n::t;
use crate::models::{Msg, SftpEntry, SftpUpdate};

use super::client::{self, Connection};
use super::manager::Command;
use super::queue;

pub(super) fn run(receiver: Receiver<Command>, tx: std::sync::mpsc::Sender<Msg>) {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };
    let mut worker = Worker {
        rt,
        tx,
        conn: None,
        cwd: "/".to_string(),
        show_hidden: false,
        host_id: String::new(),
        local_home: std::env::var("HOME").unwrap_or_default(),
    };
    while let Ok(command) = receiver.recv() {
        worker.handle(command);
    }
}

pub(super) struct Worker {
    pub(super) rt: Runtime,
    pub(super) tx: std::sync::mpsc::Sender<Msg>,
    pub(super) conn: Option<Connection>,
    pub(super) cwd: String,
    pub(super) show_hidden: bool,
    pub(super) host_id: String,
    pub(super) local_home: String,
}

impl Worker {
    pub(super) fn send_jobs(&self) {
        let _ = self.tx.send(Msg::SftpJobs(queue::snapshot()));
    }

    pub(super) fn send(&self, update: SftpUpdate) {
        let _ = self.tx.send(Msg::Sftp(update));
    }

    pub(super) fn busy(&self, status: &str) {
        self.send(SftpUpdate {
            connected: self.conn.is_some(),
            busy: true,
            path: self.cwd.clone(),
            status: status.to_string(),
            entries: None,
            progress: 0,
            local_path: None,
        });
    }

    pub(super) fn fail(&self, error: impl Into<String>) {
        self.send(SftpUpdate {
            connected: self.conn.is_some(),
            busy: false,
            path: self.cwd.clone(),
            status: error.into(),
            entries: None,
            progress: 0,
            local_path: None,
        });
    }

    pub(super) fn ensure(&mut self, host: &HostConfig) -> Result<bool, String> {
        if self.conn.is_some() && self.host_id == host.id {
            return Ok(false);
        }
        self.conn = None;
        self.cwd = "/".to_string();
        self.host_id = host.id.clone();
        let conn = client::connect(&self.rt, host)?;
        self.conn = Some(conn);
        Ok(true)
    }

    pub(super) fn list(
        &mut self,
        path: &str,
        status: &str,
        local_path: Option<String>,
    ) -> Result<(), String> {
        let Some(conn) = self.conn.as_ref() else {
            return Err(t("SFTP is not connected"));
        };
        let canonical = self
            .rt
            .block_on(conn.session.canonicalize(path))
            .map_err(|e| format!("{e}"))?;
        let mut entries: Vec<SftpEntry> = self
            .rt
            .block_on(conn.session.read_dir(canonical.as_str()))
            .map_err(|e| format!("{e}"))?
            .map(|entry| {
                let metadata = entry.metadata();
                let is_dir = metadata.is_dir();
                let kind = if is_dir {
                    "d"
                } else if metadata.is_symlink() {
                    "l"
                } else {
                    "-"
                };
                SftpEntry {
                    name: entry.file_name(),
                    size: if is_dir {
                        "—".to_string()
                    } else {
                        crate::format::format_bytes(metadata.len())
                    },
                    modified: metadata
                        .modified()
                        .ok()
                        .map(format_time)
                        .unwrap_or_default(),
                    permissions: format!("{kind}{}", metadata.permissions()),
                    is_dir,
                }
            })
            .filter(|entry| self.show_hidden || !entry.name.starts_with('.'))
            .collect();
        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        let local_home = self.local_home.clone();
        self.cwd = canonical.clone();
        self.send(SftpUpdate {
            connected: true,
            busy: false,
            path: canonical,
            status: status.to_string(),
            entries: Some(entries),
            progress: 0,
            local_path: if local_path.is_some() {
                Some(local_home)
            } else {
                None
            },
        });
        Ok(())
    }
}

fn format_time(time: SystemTime) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = (seconds / 86_400) as i64;
    let rem = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60
    )
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (if month <= 2 { y + 1 } else { y }, month as u32, day as u32)
}
