//! SSH 终端会话：PTY + 系统 ssh + 终端屏幕/渲染，单会话模型（一期先跑通单标签）。
//!
//! 输入/输出/尺寸调整全部走同一个 channel，由会话线程独占屏幕与渲染器；
//! 终端输出按 ~16ms 合并渲染，避免高频输出把 UI 拖垮。

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use portable_pty::{native_pty_system, CommandBuilder, PtyPair, PtySize};

use crate::hosts::{HostConfig, HostKind};
use crate::i18n::t;
use crate::models::{Msg, TerminalImage, TerminalUpdate};
use crate::ssh::{askpass, known_hosts};

use super::render::{Palette, TerminalRenderer};
use super::screen::TerminalScreen;

const DEFAULT_COLS: usize = 100;
const DEFAULT_ROWS: usize = 30;
const FRAME_INTERVAL: Duration = Duration::from_millis(16);

enum Command {
    Output(Vec<u8>),
    Input(Vec<u8>),
    Resize(u32, u32),
    Close,
    Eof,
}

struct Active {
    id: u64,
    input: Sender<Command>,
}

static TX: OnceLock<Sender<Msg>> = OnceLock::new();
static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static LAST_SIZE: Mutex<Option<(u32, u32)>> = Mutex::new(None);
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

fn clear_active(id: u64) {
    if let Some(mut active) = crate::lock::acquire(&ACTIVE, "terminal active") {
        if active.as_ref().is_some_and(|active| active.id == id) {
            *active = None;
        }
    }
}

/// 为当前主机打开一个有 PTY 的 SSH shell（已有活动会话时忽略）。
pub fn open(host: HostConfig) {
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
    {
        let Some(active) = crate::lock::acquire(&ACTIVE, "terminal active") else {
            return;
        };
        if active.is_some() {
            return;
        }
    }
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let (input, rx) = mpsc::channel();
    if let Some(mut active) = crate::lock::acquire(&ACTIVE, "terminal active") {
        *active = Some(Active {
            id,
            input: input.clone(),
        });
    }
    send_update(
        &tx,
        TerminalUpdate {
            has_session: true,
            running: false,
            title: host.label.clone(),
            status: t("Starting…"),
            image: None,
            image_width: 0,
            image_height: 0,
        },
    );
    let thread_name = format!("ssh-terminal-{id}");
    let _ = std::thread::Builder::new()
        .name(thread_name)
        .spawn(move || run_session(id, host, ssh, tx, rx, input));
}

fn run_session(
    id: u64,
    host: HostConfig,
    ssh: crate::hosts::SshConfig,
    tx: Sender<Msg>,
    rx: Receiver<Command>,
    input: Sender<Command>,
) {
    if let Err(error) = prepare_and_run(id, &host, &ssh, &tx, rx, input) {
        clear_active(id);
        send_update(
            &tx,
            TerminalUpdate {
                has_session: false,
                running: false,
                title: host.label,
                status: error,
                image: None,
                image_width: 0,
                image_height: 0,
            },
        );
    }
}

fn prepare_and_run(
    id: u64,
    host: &HostConfig,
    ssh: &crate::hosts::SshConfig,
    tx: &Sender<Msg>,
    rx: Receiver<Command>,
    input: Sender<Command>,
) -> Result<(), String> {
    let config_file = crate::ssh::config::materialize(&host.id, ssh)?;
    known_hosts::ensure_trusted(&config_file, &ssh.destination, true)?;

    let mut renderer = TerminalRenderer::new()?;
    let (cell_w, cell_h) = renderer.cell_size();
    let (cols, rows) = initial_size(cell_w, cell_h);

    let pty_system = native_pty_system();
    let PtyPair { slave, master } = pty_system
        .openpty(PtySize {
            rows: rows as u16,
            cols: cols as u16,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| format!("{}: {e}", t("Failed to start SSH session")))?;

    let mut command = CommandBuilder::new("ssh");
    command.arg("-F");
    command.arg(&config_file);
    command.arg("-tt");
    command.arg("-o");
    command.arg("BatchMode=no");
    command.arg("-o");
    command.arg("StrictHostKeyChecking=yes");
    command.arg("-o");
    command.arg("RequestTTY=force");
    command.env("TERM", "xterm-256color");
    let auth = askpass::register_session(&host.id, &host.label, true);
    if let Some(session) = auth.as_ref() {
        for (key, value) in &session.envs {
            command.env(key, value);
        }
    }
    command.arg(ssh.destination.trim());
    let mut child = slave
        .spawn_command(command)
        .map_err(|e| format!("{}: {e}", t("Failed to start SSH session")))?;
    drop(slave);

    let reader = master
        .try_clone_reader()
        .map_err(|e| format!("{}: {e}", t("Failed to start SSH session")))?;
    let mut writer = master
        .take_writer()
        .map_err(|e| format!("{}: {e}", t("Failed to start SSH session")))?;

    let reader_commands = input.clone();
    std::thread::Builder::new()
        .name(format!("ssh-terminal-read-{id}"))
        .spawn(move || read_pty(reader, reader_commands))
        .map_err(|e| format!("{}: {e}", t("Failed to start SSH session")))?;

    let mut screen = TerminalScreen::new(cols, rows);
    let palette = Palette::dark();
    let title = host.label.clone();
    let mut last_render = Instant::now() - FRAME_INTERVAL;
    let mut pending = false;

    send_frame(tx, &title, &mut renderer, &mut screen, &palette, true, "");
    loop {
        let event = if pending {
            let wait = FRAME_INTERVAL.saturating_sub(last_render.elapsed());
            match rx.recv_timeout(wait) {
                Ok(command) => Some(command),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match rx.recv() {
                Ok(command) => Some(command),
                Err(_) => break,
            }
        };
        let mut ended = false;
        match event {
            Some(Command::Output(bytes)) => {
                screen.feed(&bytes);
                pending = true;
            }
            Some(Command::Input(bytes)) => {
                let _ = writer.write_all(&bytes);
                let _ = writer.flush();
            }
            Some(Command::Resize(width, height)) => {
                let cols = (width as usize / renderer.cell_size().0).clamp(20, 400);
                let rows = (height as usize / renderer.cell_size().1).clamp(5, 200);
                screen.resize(cols, rows);
                let _ = master.resize(PtySize {
                    rows: rows as u16,
                    cols: cols as u16,
                    pixel_width: 0,
                    pixel_height: 0,
                });
                pending = true;
            }
            Some(Command::Close) => {
                let _ = child.kill();
                cleanup(id, auth.as_ref());
                send_update(
                    tx,
                    TerminalUpdate {
                        has_session: false,
                        running: false,
                        title: title.clone(),
                        status: t("Terminal closed"),
                        image: None,
                        image_width: 0,
                        image_height: 0,
                    },
                );
                return Ok(());
            }
            Some(Command::Eof) => {
                screen.take_bell();
                ended = true;
                pending = true;
            }
            None => pending = true,
        }
        if pending && (ended || last_render.elapsed() >= FRAME_INTERVAL) {
            send_frame(tx, &title, &mut renderer, &mut screen, &palette, !ended, "");
            pending = false;
            last_render = Instant::now();
            if ended {
                break;
            }
        }
    }

    clear_active(id);
    cleanup(id, auth.as_ref());
    send_update(
        tx,
        TerminalUpdate {
            has_session: true,
            running: false,
            title,
            status: t("Session ended"),
            image: None,
            image_width: 0,
            image_height: 0,
        },
    );
    Ok(())
}

fn cleanup(id: u64, auth: Option<&askpass::AskpassSession>) {
    clear_active(id);
    APP_CURSOR_KEYS.store(false, Ordering::Relaxed);
    BRACKETED_PASTE.store(false, Ordering::Relaxed);
    if let Some(session) = auth {
        askpass::discard_session(&session.token);
    }
}

fn read_pty(mut reader: Box<dyn Read + Send>, commands: Sender<Command>) {
    let mut buffer = [0u8; 8192];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                if commands
                    .send(Command::Output(buffer[..count].to_vec()))
                    .is_err()
                {
                    return;
                }
            }
            Err(_) => break,
        }
    }
    let _ = commands.send(Command::Eof);
}

fn initial_size(cell_w: usize, cell_h: usize) -> (usize, usize) {
    let size = crate::lock::acquire(&LAST_SIZE, "terminal size").and_then(|size| *size);
    match size {
        Some((width, height)) => (
            (width as usize / cell_w).clamp(20, 400),
            (height as usize / cell_h).clamp(5, 200),
        ),
        None => (DEFAULT_COLS, DEFAULT_ROWS),
    }
}

fn send_frame(
    tx: &Sender<Msg>,
    title: &str,
    renderer: &mut TerminalRenderer,
    screen: &mut TerminalScreen,
    palette: &Palette,
    running: bool,
    status: &str,
) {
    let screen_title = screen.title().to_string();
    let frame = renderer.render(screen, palette);
    let _ = screen.take_dirty();
    let _ = screen.take_bell();
    APP_CURSOR_KEYS.store(screen.app_cursor_keys(), Ordering::Relaxed);
    BRACKETED_PASTE.store(screen.bracketed_paste(), Ordering::Relaxed);
    if let Some(mut text) = crate::lock::acquire(&LAST_TEXT, "terminal text") {
        *text = screen.text();
    }
    let width = frame.width;
    let height = frame.height;
    send_update(
        tx,
        TerminalUpdate {
            has_session: true,
            running,
            title: if screen_title.is_empty() {
                title.to_string()
            } else {
                screen_title
            },
            status: status.to_string(),
            image: Some(TerminalImage {
                width,
                height,
                rgba: frame.pixels,
            }),
            image_width: width,
            image_height: height,
        },
    );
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

/// 关闭当前终端会话。
pub fn close() {
    if let Some(input) = active_input() {
        let _ = input.send(Command::Close);
    } else if let Some(tx) = TX.get() {
        send_update(
            tx,
            TerminalUpdate {
                has_session: false,
                running: false,
                title: String::new(),
                status: t("Terminal closed"),
                image: None,
                image_width: 0,
                image_height: 0,
            },
        );
    }
}

fn active_input() -> Option<Sender<Command>> {
    crate::lock::acquire(&ACTIVE, "terminal active")
        .and_then(|active| active.as_ref().map(|session| session.input.clone()))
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
