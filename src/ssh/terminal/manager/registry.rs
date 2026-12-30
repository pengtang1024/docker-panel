use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};

use crate::models::{Msg, TerminalTabInfo, TerminalUpdate};

use super::modes::reset_input_modes;
use super::Command;

struct SessionHandle {
    id: u64,
    host_id: String,
    title: String,
    input: Sender<Command>,
}

struct Registry {
    sessions: Vec<SessionHandle>,
    active: Option<u64>,
}

static TX: OnceLock<Sender<Msg>> = OnceLock::new();
static REGISTRY: Mutex<Registry> = Mutex::new(Registry {
    sessions: Vec::new(),
    active: None,
});
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// 由 `main` 在 AppState 创建后调用一次。
pub fn init(tx: Sender<Msg>) {
    let _ = TX.set(tx);
}

pub(super) fn sender() -> Option<Sender<Msg>> {
    TX.get().cloned()
}

pub(super) fn send_update(tx: &Sender<Msg>, update: TerminalUpdate) {
    let _ = tx.send(Msg::Terminal(update));
}

fn tabs_snapshot() -> (Vec<TerminalTabInfo>, Option<u64>, String) {
    let Some(reg) = crate::lock::acquire(&REGISTRY, "terminal registry") else {
        return (Vec::new(), None, String::new());
    };
    let active = reg.active;
    let tabs = reg
        .sessions
        .iter()
        .map(|session| TerminalTabInfo {
            id: session.id,
            title: session.title.clone(),
            active: Some(session.id) == active,
        })
        .collect();
    let title = reg
        .sessions
        .iter()
        .find(|session| Some(session.id) == active)
        .map(|session| session.title.clone())
        .unwrap_or_default();
    (tabs, active, title)
}

pub(super) fn send_tabs(tx: &Sender<Msg>, status: &str) {
    let (tabs, active, title) = tabs_snapshot();
    let has_session = active.is_some();
    send_update(
        tx,
        TerminalUpdate {
            session: active.unwrap_or(0),
            tabs: Some(tabs),
            has_session,
            running: has_session,
            title,
            status: status.to_string(),
            image: None,
            image_width: 0,
            image_height: 0,
        },
    );
}

/// 找该主机/容器已有的会话并激活；没有则返回 `None`。
pub(super) fn activate_existing(host_id: &str) -> Option<u64> {
    crate::lock::acquire(&REGISTRY, "terminal registry").and_then(|mut reg| {
        let id = reg
            .sessions
            .iter()
            .find(|session| session.host_id == host_id)
            .map(|session| session.id)?;
        reg.active = Some(id);
        Some(id)
    })
}

pub(super) fn session_count(host_id: &str) -> Option<usize> {
    let reg = crate::lock::acquire(&REGISTRY, "terminal registry")?;
    Some(
        reg.sessions
            .iter()
            .filter(|session| session.host_id == host_id)
            .count(),
    )
}

pub(super) fn register_session(
    host_id: String,
    title: String,
) -> Option<(u64, Sender<Command>, Receiver<Command>)> {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (input, rx) = mpsc::channel();
    let mut reg = crate::lock::acquire(&REGISTRY, "terminal registry")?;
    reg.sessions.push(SessionHandle {
        id,
        host_id,
        title,
        input: input.clone(),
    });
    reg.active = Some(id);
    Some((id, input, rx))
}

pub(super) fn activate_with_tx(tx: &Sender<Msg>, id: u64) {
    let input = crate::lock::acquire(&REGISTRY, "terminal registry").and_then(|mut reg| {
        let session = reg.sessions.iter().find(|session| session.id == id)?;
        let input = session.input.clone();
        reg.active = Some(id);
        Some(input)
    });
    if let Some(input) = input {
        send_tabs(tx, "");
        let _ = input.send(Command::Refresh);
    }
}

pub(super) fn active_input() -> Option<Sender<Command>> {
    crate::lock::acquire(&REGISTRY, "terminal registry").and_then(|reg| {
        let active = reg.active?;
        reg.sessions
            .iter()
            .find(|session| session.id == active)
            .map(|session| session.input.clone())
    })
}

pub(in crate::ssh::terminal) fn is_active(id: u64) -> bool {
    crate::lock::acquire(&REGISTRY, "terminal registry")
        .map(|reg| reg.active == Some(id))
        .unwrap_or(false)
}

pub(in crate::ssh::terminal) fn finish_session(id: u64, tx: &Sender<Msg>, status: &str) {
    let next_input = {
        let Some(mut reg) = crate::lock::acquire(&REGISTRY, "terminal registry") else {
            return;
        };
        let Some(position) = reg.sessions.iter().position(|session| session.id == id) else {
            return;
        };
        reg.sessions.remove(position);
        if reg.active == Some(id) {
            reg.active = reg.sessions.last().map(|session| session.id);
        }
        reg.active.and_then(|active| {
            reg.sessions
                .iter()
                .find(|session| session.id == active)
                .map(|session| session.input.clone())
        })
    };
    reset_input_modes();
    let has_session = next_input.is_some();
    send_tabs(tx, if has_session { "" } else { status });
    if let Some(input) = next_input {
        let _ = input.send(Command::Refresh);
    }
}
