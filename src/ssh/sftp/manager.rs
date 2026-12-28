//! SFTP 管理器：全局 worker 通道与对外操作入口。

use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;

use crate::hosts::{HostConfig, HostKind};
use crate::i18n::t;
use crate::models::{Msg, SftpUpdate};

use super::queue;
use super::worker;

pub(super) enum Command {
    Open(HostConfig),
    List {
        host: HostConfig,
        path: String,
        show_hidden: bool,
    },
    Enter {
        host: HostConfig,
        name: String,
        show_hidden: bool,
    },
    Up {
        host: HostConfig,
        show_hidden: bool,
    },
    Kick,
    Mkdir {
        host: HostConfig,
        name: String,
        show_hidden: bool,
    },
    Rename {
        host: HostConfig,
        name: String,
        new_name: String,
        show_hidden: bool,
    },
    Remove {
        host: HostConfig,
        name: String,
        is_dir: bool,
    },
    Chmod {
        host: HostConfig,
        name: String,
        mode: u32,
        show_hidden: bool,
    },
    ToggleHidden {
        host: HostConfig,
        show_hidden: bool,
    },
}

static TX: OnceLock<Sender<Msg>> = OnceLock::new();
static WORKER: OnceLock<Sender<Command>> = OnceLock::new();

/// 由 `main` 在 AppState 创建后调用一次。
pub fn init(tx: Sender<Msg>) {
    let _ = TX.set(tx);
}

fn send(host: HostConfig, command: impl FnOnce(HostConfig) -> Command) {
    if let Some(worker) = ensure_worker() {
        let _ = worker.send(command(host));
    }
}

fn ensure_worker() -> Option<Sender<Command>> {
    if let Some(worker) = WORKER.get() {
        return Some(worker.clone());
    }
    let tx = TX.get()?.clone();
    let (commands, receiver) = mpsc::channel();
    let _ = WORKER.set(commands.clone());
    let _ = std::thread::Builder::new()
        .name("ssh-sftp".to_string())
        .spawn(move || worker::run(receiver, tx));
    Some(commands)
}

fn local_is_ssh(host: &HostConfig) -> bool {
    if host.kind != HostKind::Ssh {
        if let Some(tx) = TX.get() {
            let _ = tx.send(Msg::Sftp(SftpUpdate {
                status: t("SFTP is only available for SSH hosts"),
                ..SftpUpdate::default()
            }));
        }
        return false;
    }
    true
}

/// 打开/刷新当前主机文件页（连接首次建立，默认进入 home）。
pub fn open(host: HostConfig) {
    if local_is_ssh(&host) {
        send(host, Command::Open);
    }
}

pub fn list(host: HostConfig, path: String, show_hidden: bool) {
    if local_is_ssh(&host) {
        send(host, |host| Command::List {
            host,
            path,
            show_hidden,
        });
    }
}

pub fn enter(host: HostConfig, name: String, show_hidden: bool) {
    if local_is_ssh(&host) {
        send(host, |host| Command::Enter {
            host,
            name,
            show_hidden,
        });
    }
}

pub fn up(host: HostConfig, show_hidden: bool) {
    if local_is_ssh(&host) {
        send(host, |host| Command::Up { host, show_hidden });
    }
}

pub fn upload(host: HostConfig, local: String, remote_dir: String) {
    if local_is_ssh(&host) {
        queue::enqueue_upload(host, local, remote_dir);
        send_jobs();
        send_kick();
    }
}

pub fn download(host: HostConfig, name: String, remote_dir: String, local_dir: String) {
    if local_is_ssh(&host) {
        queue::enqueue_download(host, name, remote_dir, local_dir);
        send_jobs();
        send_kick();
    }
}

pub fn mkdir(host: HostConfig, name: String, show_hidden: bool) {
    if local_is_ssh(&host) {
        send(host, |host| Command::Mkdir {
            host,
            name,
            show_hidden,
        });
    }
}

pub fn rename(host: HostConfig, name: String, new_name: String, show_hidden: bool) {
    if local_is_ssh(&host) {
        send(host, |host| Command::Rename {
            host,
            name,
            new_name,
            show_hidden,
        });
    }
}

pub fn remove(host: HostConfig, name: String, is_dir: bool) {
    if local_is_ssh(&host) {
        send(host, |host| Command::Remove { host, name, is_dir });
    }
}

pub fn chmod(host: HostConfig, name: String, mode: u32, show_hidden: bool) {
    if local_is_ssh(&host) {
        send(host, |host| Command::Chmod {
            host,
            name,
            mode,
            show_hidden,
        });
    }
}

pub fn toggle_hidden(host: HostConfig, show_hidden: bool) {
    if local_is_ssh(&host) {
        send(host, |host| Command::ToggleHidden { host, show_hidden });
    }
}

/// 取消当前传输（worker 在下一个分块处停止）。
pub fn cancel() {
    queue::cancel_running();
    send_jobs();
}

pub fn cancel_job(id: i32) {
    if let Ok(id) = u64::try_from(id) {
        queue::cancel(id);
        send_jobs();
    }
}

pub fn clear_jobs() {
    queue::clear_finished();
    send_jobs();
}

fn send_jobs() {
    if let Some(tx) = TX.get() {
        let _ = tx.send(Msg::SftpJobs(queue::snapshot()));
    }
}

fn send_kick() {
    if let Some(worker) = ensure_worker() {
        let _ = worker.send(Command::Kick);
    }
}
