//! 隧道管理器：规则/进程 worker 通道与对外操作入口。

use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;

use crate::hosts::{HostConfig, HostKind};
use crate::i18n::t;
use crate::models::{Msg, TunnelUpdate};

use super::worker;

pub(super) enum Command {
    Open(HostConfig),
    Save {
        host: HostConfig,
        edit_id: String,
        kind: String,
        bind_host: String,
        bind_port: String,
        target_host: String,
        target_port: String,
        auto_start: bool,
    },
    Delete(String),
    Start {
        host: HostConfig,
        id: String,
    },
    Stop(String),
}

pub(super) enum Event {
    Command(Box<Command>),
    Exited {
        id: String,
        code: Option<i32>,
        error: String,
    },
}

/// 隧道规则表单（UI → manager）。
pub struct SaveForm {
    pub edit_id: String,
    pub kind: String,
    pub bind_host: String,
    pub bind_port: String,
    pub target_host: String,
    pub target_port: String,
    pub auto_start: bool,
}

static TX: OnceLock<Sender<Msg>> = OnceLock::new();
static WORKER: OnceLock<Sender<Event>> = OnceLock::new();

pub fn init(tx: Sender<Msg>) {
    let _ = TX.set(tx);
}

fn send_event(event: Event) {
    let Some(tx) = TX.get() else {
        return;
    };
    if let Some(worker) = WORKER.get() {
        let _ = worker.send(event);
        return;
    }
    let (commands, receiver) = mpsc::channel();
    let event_tx = commands.clone();
    let tx = tx.clone();
    if std::thread::Builder::new()
        .name("ssh-tunnel".to_string())
        .spawn(move || worker::run(receiver, tx, event_tx))
        .is_err()
    {
        return;
    }
    let _ = WORKER.set(commands.clone());
    let _ = commands.send(event);
}

fn send_error() {
    if let Some(tx) = TX.get() {
        let _ = tx.send(Msg::Tunnel(TunnelUpdate {
            status: t("Tunnels are only available for SSH hosts"),
            ..TunnelUpdate::default()
        }));
    }
}

fn is_ssh(host: &HostConfig) -> bool {
    if host.kind != HostKind::Ssh {
        send_error();
        return false;
    }
    true
}

pub fn open(host: HostConfig) {
    if is_ssh(&host) {
        send_event(Event::Command(Box::new(Command::Open(host))));
    }
}

pub fn save(host: HostConfig, form: SaveForm) {
    if is_ssh(&host) {
        send_event(Event::Command(Box::new(Command::Save {
            host,
            edit_id: form.edit_id,
            kind: form.kind,
            bind_host: form.bind_host,
            bind_port: form.bind_port,
            target_host: form.target_host,
            target_port: form.target_port,
            auto_start: form.auto_start,
        })));
    }
}

pub fn delete(id: String) {
    send_event(Event::Command(Box::new(Command::Delete(id))));
}

pub fn start(host: HostConfig, id: String) {
    if is_ssh(&host) {
        send_event(Event::Command(Box::new(Command::Start { host, id })));
    }
}

pub fn stop(id: String) {
    send_event(Event::Command(Box::new(Command::Stop(id))));
}
