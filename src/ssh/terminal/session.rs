//! 单个 SSH 终端会话线程：PTY + 系统 ssh + 屏幕/渲染。
//!
//! 注册表与活动会话切换在 `manager.rs`；输入/输出/尺寸/清屏/字号都走同一 channel，
//! 由本线程独占屏幕与渲染器；终端输出按 ~16ms 合并渲染。

use std::io::Write;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use portable_pty::{native_pty_system, CommandBuilder, PtyPair, PtySize};

use crate::hosts::HostKind;
use crate::i18n::t;
use crate::models::{Msg, TerminalImage, TerminalUpdate};
use crate::ssh::askpass;

pub(super) use super::launch::Target;
use super::launch::{read_pty, ssh_command};
use super::manager::{self, Command};
use super::paint::Palette;
use super::render::TerminalRenderer;
use super::screen::TerminalScreen;

const DEFAULT_COLS: usize = 100;
const DEFAULT_ROWS: usize = 30;
const FRAME_INTERVAL: Duration = Duration::from_millis(16);

pub(super) fn spawn(
    id: u64,
    target: Target,
    tx: Sender<Msg>,
    rx: Receiver<Command>,
    input: Sender<Command>,
) {
    let thread_name = format!("ssh-terminal-{id}");
    if let Err(error) = std::thread::Builder::new()
        .name(thread_name)
        .spawn(move || run_session(id, target, tx, rx, input))
    {
        eprintln!("[terminal] spawn session failed: {error}");
    }
}

fn run_session(
    id: u64,
    target: Target,
    tx: Sender<Msg>,
    rx: Receiver<Command>,
    input: Sender<Command>,
) {
    if let Err(error) = prepare_and_run(id, &target, &tx, rx, input) {
        eprintln!("[terminal] session {id} failed: {error}");
        manager::finish_session(id, &tx, &error);
    }
}

struct FrameContext {
    id: u64,
    tx: Sender<Msg>,
    title: String,
    renderer: TerminalRenderer,
    palette: Palette,
}

impl FrameContext {
    fn send(
        &mut self,
        screen: &mut TerminalScreen,
        running: bool,
        status: &str,
        scroll_offset: usize,
    ) {
        if !manager::is_active(self.id) {
            return;
        }
        let screen_title = screen.title().to_string();
        let frame = self.renderer.render(screen, &self.palette, scroll_offset);
        let _ = screen.take_dirty();
        let _ = screen.take_bell();
        manager::publish_screen(screen);
        let width = frame.width;
        let height = frame.height;
        let _ = self.tx.send(Msg::Terminal(TerminalUpdate {
            session: self.id,
            tabs: None,
            has_session: true,
            running,
            title: if screen_title.is_empty() {
                self.title.clone()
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
        }));
    }
}

fn prepare_and_run(
    id: u64,
    target: &Target,
    tx: &Sender<Msg>,
    rx: Receiver<Command>,
    input: Sender<Command>,
) -> Result<(), String> {
    // 先决定启动命令与错误文案：SSH shell / 容器 shell 共用下面的 PTY 循环。
    let (title, command, auth, start_error) = match target {
        Target::Ssh { host, ssh } => {
            let (command, auth) = ssh_command(host, ssh, None)?;
            (
                host.label.clone(),
                command,
                auth,
                t("Failed to start SSH session"),
            )
        }
        Target::Container {
            host,
            container_id,
            title,
        } => {
            let (command, auth) = if host.kind == HostKind::Ssh {
                let ssh = host
                    .ssh
                    .as_ref()
                    .ok_or_else(|| t("SSH host is missing connection settings"))?;
                let remote = format!("docker exec -it {container_id} sh");
                ssh_command(host, ssh, Some(remote))?
            } else {
                let mut command = CommandBuilder::new("docker");
                command.arg("exec");
                command.arg("-it");
                command.arg(container_id);
                command.arg("sh");
                command.env("TERM", "xterm-256color");
                (command, None)
            };
            (
                title.clone(),
                command,
                auth,
                t("Failed to start container shell"),
            )
        }
    };

    let renderer = TerminalRenderer::with_size(manager::font_size())?;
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
        .map_err(|e| format!("{start_error}: {e}"))?;

    let mut child = slave
        .spawn_command(command)
        .map_err(|e| format!("{start_error}: {e}"))?;
    drop(slave);

    let reader = master
        .try_clone_reader()
        .map_err(|e| format!("{start_error}: {e}"))?;
    let mut writer = master
        .take_writer()
        .map_err(|e| format!("{start_error}: {e}"))?;

    let reader_commands = input.clone();
    std::thread::Builder::new()
        .name(format!("ssh-terminal-read-{id}"))
        .spawn(move || read_pty(reader, reader_commands))
        .map_err(|e| format!("{start_error}: {e}"))?;

    let mut screen = TerminalScreen::new(cols, rows);
    let mut frame = FrameContext {
        id,
        tx: tx.clone(),
        title,
        renderer,
        palette: Palette::dark(),
    };
    let mut scroll_offset = 0usize;
    frame.send(&mut screen, true, "", scroll_offset);
    let mut last_render = Instant::now();
    let mut pending = false;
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
        match event {
            Some(Command::Output(bytes)) => {
                screen.feed(&bytes);
                pending = true;
            }
            Some(Command::Input(bytes)) => {
                scroll_offset = 0;
                let _ = writer.write_all(&bytes);
                let _ = writer.flush();
            }
            Some(Command::Resize(width, height)) => {
                let (cell_w, cell_h) = frame.renderer.cell_size();
                let cols = (width as usize / cell_w).clamp(20, 400);
                let rows = (height as usize / cell_h).clamp(5, 200);
                screen.resize(cols, rows);
                scroll_offset = scroll_offset.min(screen.scrollback.len());
                let _ = master.resize(PtySize {
                    rows: rows as u16,
                    cols: cols as u16,
                    pixel_width: 0,
                    pixel_height: 0,
                });
                pending = true;
            }
            Some(Command::Refresh) => {
                pending = true;
                last_render = Instant::now() - FRAME_INTERVAL;
            }
            Some(Command::Clear) => {
                screen.clear_view();
                scroll_offset = 0;
                pending = true;
                last_render = Instant::now() - FRAME_INTERVAL;
            }
            Some(Command::Zoom(delta)) => {
                let size = (manager::font_size() + delta as f32).clamp(9.0, 28.0);
                if let Ok(renderer) = TerminalRenderer::with_size(size) {
                    let (cell_w, cell_h) = renderer.cell_size();
                    let (cols, rows) = match manager::last_size() {
                        Some((width, height)) => (
                            (width as usize / cell_w).clamp(20, 400),
                            (height as usize / cell_h).clamp(5, 200),
                        ),
                        None => (screen.cols(), screen.rows()),
                    };
                    screen.resize(cols, rows);
                    scroll_offset = scroll_offset.min(screen.scrollback.len());
                    let _ = master.resize(PtySize {
                        rows: rows as u16,
                        cols: cols as u16,
                        pixel_width: 0,
                        pixel_height: 0,
                    });
                    manager::set_font_size(size);
                    frame.renderer = renderer;
                    pending = true;
                    last_render = Instant::now() - FRAME_INTERVAL;
                }
            }
            Some(Command::ScrollPage(direction)) => {
                let page = screen.rows().saturating_sub(1).max(1) as i32;
                let next = scroll_offset as i32 + direction * page;
                scroll_offset = next.clamp(0, screen.scrollback.len() as i32) as usize;
                pending = true;
                last_render = Instant::now() - FRAME_INTERVAL;
            }
            Some(Command::Scroll(lines)) => {
                let next = scroll_offset as i32 + lines;
                scroll_offset = next.clamp(0, screen.scrollback.len() as i32) as usize;
                pending = true;
                last_render = Instant::now() - FRAME_INTERVAL;
            }
            Some(Command::Close) => {
                let _ = child.kill();
                cleanup(id, auth.as_ref());
                manager::finish_session(id, tx, &t("Terminal closed"));
                return Ok(());
            }
            Some(Command::Eof) => break,
            None => pending = true,
        }
        if pending && last_render.elapsed() >= FRAME_INTERVAL {
            frame.send(&mut screen, true, "", scroll_offset);
            pending = false;
            last_render = Instant::now();
        }
    }

    cleanup(id, auth.as_ref());
    manager::finish_session(id, tx, &t("Session ended"));
    Ok(())
}

fn cleanup(id: u64, auth: Option<&askpass::AskpassSession>) {
    let _ = id;
    manager::reset_input_modes();
    if let Some(session) = auth {
        askpass::discard_session(&session.token);
    }
}

fn initial_size(cell_w: usize, cell_h: usize) -> (usize, usize) {
    match manager::last_size() {
        Some((width, height)) => (
            (width as usize / cell_w).clamp(20, 400),
            (height as usize / cell_h).clamp(5, 200),
        ),
        None => (DEFAULT_COLS, DEFAULT_ROWS),
    }
}
