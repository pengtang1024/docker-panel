//! 锁外灌入：SSH 提示、终端、SFTP、隧道状态

use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::slint_gen::{
    MainWindow, SftpEntryRow, SftpJobRow, SftpState, SshPromptState, TerminalState, TerminalTabRow,
    TunnelRow, TunnelState,
};
use crate::ui_update::DrainResult;

/// 把 SSH 提示 / 终端 / SFTP / 隧道快照灌入 Slint（须在 UI 线程调用）。
pub(super) fn apply(ui: &MainWindow, res: &DrainResult) {
    if let Some(view) = res.ssh_prompt.as_ref() {
        let ps = ui.global::<SshPromptState>();
        ps.set_title(SharedString::from(view.title.as_str()));
        ps.set_message(SharedString::from(view.message.as_str()));
        ps.set_detail(SharedString::from(view.detail.as_str()));
        ps.set_input_label(SharedString::from(view.input_label.as_str()));
        ps.set_confirm_label(SharedString::from(view.confirm_label.as_str()));
        ps.set_cancel_label(SharedString::from(view.cancel_label.as_str()));
        ps.set_show_input(view.show_input);
        ps.set_mask_input(view.mask_input);
        ps.set_input(SharedString::from(""));
        ps.set_open(true);
    }
    if res.ssh_prompt_close == Some(true) {
        let ps = ui.global::<SshPromptState>();
        ps.set_open(false);
        ps.set_input(SharedString::from(""));
    }
    if let Some(update) = res.terminal.as_ref() {
        let ts = ui.global::<TerminalState>();
        if let Some(tabs) = update.tabs.as_ref() {
            let rows: Vec<TerminalTabRow> = tabs
                .iter()
                .map(|tab| TerminalTabRow {
                    id: tab.id as i32,
                    title: SharedString::from(tab.title.as_str()),
                    active: tab.active,
                })
                .collect();
            ts.set_tabs(ModelRc::from(Rc::new(VecModel::from(rows))));
            ts.set_active_session(update.session as i32);
        }
        if update.tabs.is_some() || update.session as i32 == ts.get_active_session() {
            ts.set_has_session(update.has_session);
            ts.set_running(update.running);
            ts.set_title(SharedString::from(update.title.as_str()));
            ts.set_status(SharedString::from(update.status.as_str()));
            if let Some(image) = update.image.as_ref() {
                let buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                    &image.rgba,
                    image.width,
                    image.height,
                );
                ts.set_screen(slint::Image::from_rgba8(buffer));
            }
            ts.set_image_width(update.image_width as i32);
            ts.set_image_height(update.image_height as i32);
        }
    }
    if let Some(update) = res.sftp.as_ref() {
        let ss = ui.global::<SftpState>();
        ss.set_connected(update.connected);
        ss.set_busy(update.busy);
        ss.set_path(SharedString::from(update.path.as_str()));
        ss.set_status(SharedString::from(update.status.as_str()));
        ss.set_progress(update.progress);
        if let Some(local_path) = update.local_path.as_ref() {
            ss.set_local_path(SharedString::from(local_path.as_str()));
        }
        if let Some(entries) = update.entries.as_ref() {
            let rows: Vec<SftpEntryRow> = entries
                .iter()
                .map(|entry| SftpEntryRow {
                    name: SharedString::from(entry.name.as_str()),
                    size: SharedString::from(entry.size.as_str()),
                    modified: SharedString::from(entry.modified.as_str()),
                    permissions: SharedString::from(entry.permissions.as_str()),
                    is_dir: entry.is_dir,
                })
                .collect();
            ss.set_entries(ModelRc::from(Rc::new(VecModel::from(rows))));
            ss.set_selected(SharedString::from(""));
            ss.set_selected_is_dir(false);
        }
    }
    if let Some(jobs) = res.sftp_jobs.as_ref() {
        let ss = ui.global::<SftpState>();
        let rows: Vec<SftpJobRow> = jobs
            .iter()
            .map(|job| SftpJobRow {
                id: job.id as i32,
                label: SharedString::from(job.label.as_str()),
                state: SharedString::from(job.state.as_str()),
                progress: job.progress,
                cancellable: job.cancellable,
            })
            .collect();
        ss.set_jobs(ModelRc::from(Rc::new(VecModel::from(rows))));
    }
    if let Some(update) = res.tunnel.as_ref() {
        let ts = ui.global::<TunnelState>();
        ts.set_status(SharedString::from(update.status.as_str()));
        if let Some(rules) = update.rules.as_ref() {
            let rows: Vec<TunnelRow> = rules
                .iter()
                .map(|rule| TunnelRow {
                    id: SharedString::from(rule.id.as_str()),
                    host_id: SharedString::from(rule.host_id.as_str()),
                    kind: SharedString::from(rule.kind.as_str()),
                    bind_host: SharedString::from(rule.bind_host.as_str()),
                    bind_port: SharedString::from(rule.bind_port.as_str()),
                    target_host: SharedString::from(rule.target_host.as_str()),
                    target_port: SharedString::from(rule.target_port.as_str()),
                    auto_start: rule.auto_start,
                    bind_text: SharedString::from(rule.bind_text.as_str()),
                    target_text: SharedString::from(rule.target_text.as_str()),
                    running: rule.running,
                    status: SharedString::from(rule.status.as_str()),
                })
                .collect();
            ts.set_rules(ModelRc::from(Rc::new(VecModel::from(rows))));
        }
    }
}
