//! 终端会话管理器：多标签注册表、活动会话切换与输入/尺寸/字号命令。

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};

use crate::hosts::{HostConfig, HostKind};
use crate::i18n::t;
use crate::models::{Msg, TerminalTabInfo, TerminalUpdate};

use super::screen::TerminalScreen;
use super::session;

pub(super) enum Command {
    Output(Vec<u8>),
    Input(Vec<u8>),
    Resize(u32, u32),
    Refresh,
    Clear,
    Zoom(i32),
    ScrollPage(i32),
    Scroll(i32),
    Close,
    Eof,
}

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
static LAST_SIZE: Mutex<Option<(u32, u32)>> = Mutex::new(None);
static FONT_SIZE: Mutex<f32> = Mutex::new(14.0);
static APP_CURSOR_KEYS: AtomicBool = AtomicBool::new(false);
static BRACKETED_PASTE: AtomicBool = AtomicBool::new(false);
static LAST_TEXT: Mutex<String> = Mutex::new(String::new());

/// 由 `main` 在 AppState 创建后调用一次。
pub fn init(tx: Sender<Msg>) {
    let _ = TX.set(tx);
}

fn send_update(tx: &Sender<Msg>, update: TerminalUpdate) {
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

fn send_tabs(tx: &Sender<Msg>, status: &str) {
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

/// 为当前主机打开终端：已存在该主机的会话则激活，否则新建。
pub fn open(host: HostConfig) {
    ensure(host, false);
}

/// 新建一个会话标签（即使该主机已有会话）。
pub fn open_new(host: HostConfig) {
    ensure(host, true);
}

/// 在运行中容器里打开 `docker exec` 交互 shell；同一容器重复打开只激活已有标签。
pub fn open_container(host: HostConfig, container_id: String, container_name: String) {
    let Some(tx) = TX.get().cloned() else {
        return;
    };
    if host.kind == HostKind::Ssh && host.ssh.is_none() {
        send_update(
            &tx,
            TerminalUpdate {
                status: t("SSH host is missing connection settings"),
                ..TerminalUpdate::default()
            },
        );
        return;
    }
    let key = format!("{}::container::{}", host.id, container_id);
    let existing = crate::lock::acquire(&REGISTRY, "terminal registry").and_then(|mut reg| {
        let id = reg
            .sessions
            .iter()
            .find(|session| session.host_id == key)
            .map(|session| session.id)?;
        reg.active = Some(id);
        Some(id)
    });
    if let Some(id) = existing {
        activate_with_tx(&tx, id);
        return;
    }
    let title = if host.kind == HostKind::Ssh {
        format!("{} · {}", container_name, host.label)
    } else {
        container_name
    };
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (input, rx) = mpsc::channel();
    {
        let Some(mut reg) = crate::lock::acquire(&REGISTRY, "terminal registry") else {
            return;
        };
        reg.sessions.push(SessionHandle {
            id,
            host_id: key,
            title: title.clone(),
            input: input.clone(),
        });
        reg.active = Some(id);
    }
    send_tabs(&tx, &t("Starting…"));
    session::spawn(
        id,
        session::Target::Container {
            host,
            container_id,
            title,
        },
        tx,
        rx,
        input,
    );
}

fn ensure(host: HostConfig, force_new: bool) {
    let Some(tx) = TX.get().cloned() else {
        return;
    };
    if host.kind != HostKind::Ssh {
        send_update(
            &tx,
            TerminalUpdate {
                status: t("Terminal is only available for SSH hosts"),
                ..TerminalUpdate::default()
            },
        );
        return;
    }
    let Some(ssh) = host.ssh.clone() else {
        return;
    };
    if !force_new {
        let existing = crate::lock::acquire(&REGISTRY, "terminal registry").and_then(|mut reg| {
            let id = reg
                .sessions
                .iter()
                .find(|session| session.host_id == host.id)
                .map(|session| session.id)?;
            reg.active = Some(id);
            Some(id)
        });
        if let Some(id) = existing {
            activate_with_tx(&tx, id);
            return;
        }
    }
    let title = {
        let Some(reg) = crate::lock::acquire(&REGISTRY, "terminal registry") else {
            return;
        };
        let count = reg
            .sessions
            .iter()
            .filter(|session| session.host_id == host.id)
            .count();
        if count == 0 {
            host.label.clone()
        } else {
            format!("{} #{}", host.label, count + 1)
        }
    };
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (input, rx) = mpsc::channel();
    {
        let Some(mut reg) = crate::lock::acquire(&REGISTRY, "terminal registry") else {
            return;
        };
        reg.sessions.push(SessionHandle {
            id,
            host_id: host.id.clone(),
            title,
            input: input.clone(),
        });
        reg.active = Some(id);
    }
    send_tabs(&tx, &t("Starting…"));
    session::spawn(id, session::Target::Ssh { host, ssh }, tx, rx, input);
}

fn activate_with_tx(tx: &Sender<Msg>, id: u64) {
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

/// 切换标签（Slint 的 int id）。
pub fn select_tab(id: i32) {
    let Ok(id) = u64::try_from(id) else {
        return;
    };
    if let Some(tx) = TX.get() {
        activate_with_tx(tx, id);
    }
}

fn active_input() -> Option<Sender<Command>> {
    crate::lock::acquire(&REGISTRY, "terminal registry").and_then(|reg| {
        let active = reg.active?;
        reg.sessions
            .iter()
            .find(|session| session.id == active)
            .map(|session| session.input.clone())
    })
}

pub(super) fn is_active(id: u64) -> bool {
    crate::lock::acquire(&REGISTRY, "terminal registry")
        .map(|reg| reg.active == Some(id))
        .unwrap_or(false)
}

pub(super) fn last_size() -> Option<(u32, u32)> {
    crate::lock::acquire(&LAST_SIZE, "terminal size").and_then(|size| *size)
}

pub(super) fn font_size() -> f32 {
    crate::lock::acquire(&FONT_SIZE, "terminal font")
        .map(|size| *size)
        .unwrap_or(14.0)
}

pub(super) fn set_font_size(size: f32) {
    if let Some(mut current) = crate::lock::acquire(&FONT_SIZE, "terminal font") {
        *current = size;
    }
}

pub(super) fn publish_screen(screen: &TerminalScreen) {
    APP_CURSOR_KEYS.store(screen.app_cursor_keys(), Ordering::Relaxed);
    BRACKETED_PASTE.store(screen.bracketed_paste(), Ordering::Relaxed);
    if let Some(mut text) = crate::lock::acquire(&LAST_TEXT, "terminal text") {
        *text = screen.text();
    }
}

pub(super) fn reset_input_modes() {
    APP_CURSOR_KEYS.store(false, Ordering::Relaxed);
    BRACKETED_PASTE.store(false, Ordering::Relaxed);
}

pub(super) fn finish_session(id: u64, tx: &Sender<Msg>, status: &str) {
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

/// 终端输入：已编码好的字节（文本 / 转义序列）。
pub fn send_input(bytes: Vec<u8>) {
    if bytes.is_empty() {
        return;
    }
    if let Some(input) = active_input() {
        let _ = input.send(Command::Input(bytes));
    }
}

/// 终端视口尺寸（像素）；会缓存最新值，供尚未创建的会话初始化使用。
pub fn resize(width: i32, height: i32) {
    if width <= 0 || height <= 0 {
        return;
    }
    let width = width as u32;
    let height = height as u32;
    if let Some(mut size) = crate::lock::acquire(&LAST_SIZE, "terminal size") {
        *size = Some((width, height));
    }
    if let Some(input) = active_input() {
        let _ = input.send(Command::Resize(width, height));
    }
}

/// 关闭当前标签；由会话线程摘除并回传标签列表。
pub fn close() {
    if let Some(input) = active_input() {
        let _ = input.send(Command::Close);
    } else if let Some(tx) = TX.get() {
        send_tabs(tx, &t("Terminal closed"));
    }
}

/// 清屏（保留回滚已清空语义，由活动会话处理）。
pub fn clear() {
    if let Some(input) = active_input() {
        let _ = input.send(Command::Clear);
    }
}

/// 调整活动会话字号（±1px，范围 9–28）。
pub fn zoom(delta: i32) {
    if let Some(input) = active_input() {
        let _ = input.send(Command::Zoom(delta));
    }
}

/// 回滚一页：正数向上（更早），负数向下（回到实时）。
pub fn scroll_page(direction: i32) {
    if let Some(input) = active_input() {
        let _ = input.send(Command::ScrollPage(direction));
    }
}

/// 鼠标滚轮：按像素增量换算行数并回滚（向上为正）。
pub fn scroll_wheel(delta_px: i32) {
    let lines = super::input::wheel_lines(delta_px);
    if lines != 0 {
        if let Some(input) = active_input() {
            let _ = input.send(Command::Scroll(lines));
        }
    }
}

pub fn app_cursor_keys() -> bool {
    APP_CURSOR_KEYS.load(Ordering::Relaxed)
}

pub fn bracketed_paste() -> bool {
    BRACKETED_PASTE.load(Ordering::Relaxed)
}

pub fn screen_text() -> String {
    crate::lock::acquire(&LAST_TEXT, "terminal text")
        .map(|text| text.clone())
        .unwrap_or_default()
}
