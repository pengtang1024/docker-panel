//! 主机切换与主机级后台任务编排。
//!
//! 约束：
//! - 同一时间只有一个“活动主机”，其客户端写入 `docker::set_active`；
//! - 切换时递增 `host_generation`，旧的事件/采样/刷新任务据此退出并丢弃结果；
//! - 非活动主机只做低频 `info` 探测，用于主机栏状态与计数；
//! - 任何一台主机失败都只更新自己的状态，不影响其它主机。
//!
//! 按职责拆分：`form` 处理弹窗表单（新增 / 编辑 / 测试连接），
//! `probe` 处理非活动主机的后台探测与按需建连。

mod form;
mod picker;
mod probe;
mod target;

use std::sync::atomic::Ordering;

use crate::hosts::{self, HostKind, HostStatus};
use crate::i18n::t;
use crate::models::Msg;
use crate::ui_state::SharedState;

pub use form::{save_host, test_form};
pub use picker::{
    cancel as cancel_picker, candidate_action, open as open_picker, refresh as refresh_picker,
    CandidateStatus, HostPicker,
};
pub use probe::reprobe_host;
use probe::spawn_probe_loop;

/// SSH 握手串行化：避免切换与后台探测同时对同一台主机建两条隧道。
static CONNECT_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// 弹窗表单（Rust 侧不直接依赖 Slint 生成类型）。
#[derive(Clone, Debug, Default)]
pub struct HostForm {
    pub id: Option<String>,
    pub label: String,
    pub destination: String,
    pub port: String,
    pub user: String,
    pub identity_file: String,
    pub certificate_files: String,
    pub proxy_jump: String,
    pub extra_options: String,
    pub auth: crate::hosts::AuthMode,
    pub timeout: String,
    pub remote_socket: String,
}

/// 启动：广播主机列表，连接活动主机并启动后台探测。
pub fn spawn_startup(state: &SharedState) {
    let state_s = state.clone();
    send_msg(&state_s, Msg::HostsChanged);
    spawn_probe_loop(&state_s);
    let active = state_s
        .lock()
        .map(|s| s.active_host_id())
        .unwrap_or_else(|_| "local".into());
    switch_to(state_s, active, true);
}

/// 切换活动主机。`force = true` 时即使 ID 相同也重新连接（编辑连接参数后使用）。
pub fn switch_to(state: SharedState, id: String, force: bool) {
    let (tx, generation) = {
        let Ok(mut s) = state.lock() else {
            crate::lock::poison("host_switch::switch_to");
            return;
        };
        if !force && s.hosts.active_id() == id {
            return;
        }
        if s.switching {
            return;
        }
        let gen = s.host_generation.fetch_add(1, Ordering::AcqRel) + 1;
        s.switching = true;
        s.reset_workspace();
        if let Some(rt) = s.hosts.get(&id) {
            if rt.config.kind == HostKind::Ssh {
                s.hosts
                    .set_status(&id, HostStatus::Connecting, String::new());
            }
        }
        (s.tx.clone(), gen)
    };
    let _ = tx.send(Msg::WorkspaceCleared);
    let _ = tx.send(Msg::HostsChanged);
    let state_t = state.clone();
    let rt = match state.lock() {
        Ok(s) => s.rt.handle().clone(),
        Err(_) => {
            crate::lock::poison("host_switch::switch_to");
            return;
        }
    };
    rt.spawn(async move {
        let config = state_t
            .lock()
            .ok()
            .and_then(|s| s.hosts.get(&id).map(|h| h.config.clone()));
        let Some(config) = config else {
            finish_switch_failed(&state_t, &id, generation, t("Host not found"));
            return;
        };
        let _guard = CONNECT_LOCK.lock().await;
        let res = hosts::connect_runtime_with_prompt(&config, true).await;
        let Ok(mut s) = state_t.lock() else {
            crate::lock::poison("host_switch::switch_to::apply");
            return;
        };
        if s.host_generation.load(Ordering::Acquire) != generation {
            return; // 期间又切换了，丢弃本次结果
        }
        s.switching = false;
        match res {
            Ok(connected) => {
                let endpoint = connected.endpoint.clone();
                if let Some(rt) = s.hosts.get_mut(&id) {
                    rt.client = Some(connected.client.clone());
                    rt.endpoint = Some(endpoint.clone());
                    rt.status = HostStatus::Connected;
                    rt.last_error.clear();
                }
                s.hosts.set_active(&id);
                let _ = s.hosts.save();
                let tx = s.tx.clone();
                drop(s);
                crate::docker::set_active(Some(connected.client), Some(endpoint));
                let _ = tx.send(Msg::ActiveHostChanged(id.clone()));
                let _ = tx.send(Msg::HostsChanged);
                crate::bootstrap::spawn_initial_load(&state_t);
                crate::bootstrap::spawn_stats_interval(&state_t);
                crate::bootstrap::spawn_disk_usage_interval(&state_t);
                crate::event_watch::spawn(&state_t);
            }
            Err(e) => {
                if let Some(rt) = s.hosts.get_mut(&id) {
                    rt.client = None;
                    rt.endpoint = None;
                }
                s.hosts.set_status(&id, HostStatus::Error, e.clone());
                s.hosts.set_active(&id);
                let _ = s.hosts.save();
                let tx = s.tx.clone();
                drop(s);
                crate::docker::set_active(None, None);
                let _ = tx.send(Msg::ActiveHostChanged(id.clone()));
                let _ = tx.send(Msg::HostsChanged);
                let _ = tx.send(Msg::HostSwitchFailed(e));
            }
        }
    });
}

/// 删除主机。删除活动主机时自动切回本地。
pub fn delete_host(state: SharedState, id: String) {
    let (removed, was_active) = {
        let Ok(mut s) = state.lock() else {
            return;
        };
        let was_active = s.hosts.active_id() == id;
        if s.hosts.remove(&id).is_err() {
            return;
        }
        if was_active {
            s.hosts.set_active("local");
        }
        let _ = s.hosts.save();
        (true, was_active)
    };
    if !removed {
        return;
    }
    crate::ssh::askpass::clear_host_credentials(&id);
    send_msg(&state, Msg::HostsChanged);
    send_msg(&state, Msg::HostDialogClose);
    if was_active {
        switch_to(state, "local".into(), true);
    }
}

fn finish_switch_failed(state: &SharedState, id: &str, generation: u64, err: String) {
    if let Ok(mut s) = state.lock() {
        if s.host_generation.load(Ordering::Acquire) != generation {
            return;
        }
        s.switching = false;
        if let Some(rt) = s.hosts.get_mut(id) {
            rt.client = None;
            rt.endpoint = None;
        }
        s.hosts.set_status(id, HostStatus::Error, err.clone());
        s.hosts.set_active(id);
        let _ = s.hosts.save();
        let tx = s.tx.clone();
        drop(s);
        crate::docker::set_active(None, None);
        let _ = tx.send(Msg::ActiveHostChanged(id.to_string()));
        let _ = tx.send(Msg::HostsChanged);
        let _ = tx.send(Msg::HostSwitchFailed(err));
    }
}

pub(super) fn send_msg(state: &SharedState, msg: Msg) {
    if let Ok(s) = state.lock() {
        let _ = s.tx.send(msg);
    }
}
