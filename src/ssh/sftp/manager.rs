//! SFTP 管理器：全局 worker 通道与对外操作入口。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;

use crate::hosts::{HostConfig, HostKind};
use crate::i18n::t;
use crate::models::{Msg, SftpUpdate};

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
    Upload {
        host: HostConfig,
        local: String,
        show_hidden: bool,
    },
    Download {
        host: HostConfig,
        name: String,
        local_dir: String,
        show_hidden: bool,
    },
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
static CANCEL: AtomicBool = AtomicBool::new(false);

/// 由 `main` 在 AppState 创建后调用一次。
pub fn init(tx: Sender<Msg>) {
    let _ = TX.set(tx);
}

fn send(host: HostConfig, command: impl FnOnce(HostConfig) -> Command) {
    let Some(tx) = TX.get().cloned() else {
        return;
    };
    let Some(worker) = WORKER.get() else {
        let (commands, receiver) = mpsc::channel();
        let _ = WORKER.set(commands.clone());
        let _ = std::thread::Builder::new()
            .name("ssh-sftp".to_string())
            .spawn(move || worker::run(receiver, tx.clone()));
        if let Some(sender) = WORKER.get() {
            let _ = sender.send(command(host));
        }
        return;
    };
    let _ = worker.send(command(host));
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

pub fn upload(host: HostConfig, local: String, show_hidden: bool) {
    if local_is_ssh(&host) {
        send(host, |host| Command::Upload {
            host,
            local,
            show_hidden,
        });
    }
}

pub fn download(host: HostConfig, name: String, local_dir: String, show_hidden: bool) {
    if local_is_ssh(&host) {
        send(host, |host| Command::Download {
            host,
            name,
            local_dir,
            show_hidden,
        });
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
    CANCEL.store(true, Ordering::Relaxed);
}

pub(super) fn take_cancel() -> bool {
    CANCEL.swap(false, Ordering::Relaxed)
}

pub(super) fn is_cancelled() -> bool {
    CANCEL.load(Ordering::Relaxed)
}
