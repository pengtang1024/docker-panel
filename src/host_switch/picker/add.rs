//! 候选行的动作：添加并连接、重试、打开已添加的主机。
//!
//! 「添加并连接」先建连、成功后才激活工作区；失败时保留当前主机、
//! 弹窗不关，只在候选行上显示原因。

use std::sync::atomic::Ordering;

use crate::hosts::{self, HostConfig, HostKind, ProbeFailure, ProbeStage, SshConfig};
use crate::models::Msg;
use crate::ui_state::SharedState;

use super::{send_changed, with_entry, CandidateStatus, DEFAULT_SOCKET};

/// 候选行主按钮：按当前状态分派（`key` 为候选唯一键）。
pub fn candidate_action(state: SharedState, key: String) {
    let (status, host_id) = match state.lock() {
        Ok(s) => match s.host_picker.entries.iter().find(|c| c.key == key) {
            Some(c) => (c.status, c.host_id.clone()),
            None => return,
        },
        Err(_) => {
            crate::lock::poison("host_switch::picker::candidate_action");
            return;
        }
    };
    match status {
        CandidateStatus::Added => {
            if let Some(id) = host_id {
                close_dialog(&state);
                crate::host_switch::switch_to(state, id, false);
            }
        }
        CandidateStatus::Failed if host_id.is_some() => {
            retry_connect(state, key, host_id.unwrap_or_default())
        }
        CandidateStatus::Ready => add_and_connect(state, key),
        CandidateStatus::Idle | CandidateStatus::Failed => super::probe::reprobe(state, &key),
        CandidateStatus::Probing | CandidateStatus::Adding => {}
    }
}

fn close_dialog(state: &SharedState) {
    if let Ok(s) = state.lock() {
        let _ = s.tx.send(Msg::HostDialogClose);
    }
}

/// 把候选加入主机栏（已存在同目标时直接复用），然后后台建连。
fn add_and_connect(state: SharedState, key: String) {
    let (id, generation) = {
        let Ok(mut s) = state.lock() else {
            return;
        };
        // 同一时刻只允许一条「添加并连接」在跑，避免连续点击把活动主机
        // 来回切换。
        if s.host_picker
            .entries
            .iter()
            .any(|c| c.status == CandidateStatus::Adding)
        {
            return;
        }
        // 先落到局部变量：否则迭代器的临时借用会活到 if 块末尾，
        // 块内的可变借用 / drop(s) / 移动 state 都会被拒绝。
        let Some((alias, destination, identity_file)) = s
            .host_picker
            .entries
            .iter()
            .find(|c| c.key == key)
            .map(|c| {
                (
                    c.alias.clone(),
                    c.destination.clone(),
                    c.identity_file.clone(),
                )
            })
        else {
            return;
        };
        let existing = s
            .hosts
            .iter()
            .find(|h| {
                h.config
                    .ssh
                    .as_ref()
                    .is_some_and(|ssh| ssh.destination.eq_ignore_ascii_case(&destination))
            })
            .map(|h| h.config.id.clone());
        if let Some(existing) = existing {
            if let Some(c) = s.host_picker.entries.iter_mut().find(|c| c.key == key) {
                c.status = CandidateStatus::Added;
                c.host_id = Some(existing.clone());
            }
            let tx = s.tx.clone();
            drop(s);
            let _ = tx.send(Msg::HostDialogClose);
            crate::host_switch::switch_to(state, existing, false);
            return;
        }
        let cfg = HostConfig {
            id: hosts::new_host_id(&alias, &destination),
            label: alias.clone(),
            kind: HostKind::Ssh,
            enabled: true,
            ssh: Some(SshConfig {
                destination: destination.clone(),
                identity_files: if identity_file.trim().is_empty() {
                    Vec::new()
                } else {
                    vec![identity_file]
                },
                remote_socket: DEFAULT_SOCKET.to_string(),
                connect_timeout_secs: 8,
                ..SshConfig::default()
            }),
        };
        if let Err(e) = cfg.validate() {
            mark_failed(&mut s, &key, "Application connection failed", &e);
            return;
        }
        if let Err(e) = s.hosts.add(cfg.clone()) {
            mark_failed(&mut s, &key, "Application connection failed", &e);
            return;
        }
        let _ = s.hosts.save();
        if let Some(c) = s.host_picker.entries.iter_mut().find(|c| c.key == key) {
            c.status = CandidateStatus::Adding;
            c.host_id = Some(cfg.id.clone());
        }
        let generation = s.host_picker.generation;
        let _ = s.tx.send(Msg::HostsChanged);
        (cfg.id, generation)
    };
    spawn_connect(state, key, id, generation);
}

/// 对已加入主机栏但连接失败的候选重试建连。
fn retry_connect(state: SharedState, key: String, id: String) {
    let generation = {
        let Ok(mut s) = state.lock() else {
            return;
        };
        if s.host_picker
            .entries
            .iter()
            .any(|c| c.status == CandidateStatus::Adding)
        {
            return;
        }
        if let Some(c) = s.host_picker.entries.iter_mut().find(|c| c.key == key) {
            c.status = CandidateStatus::Adding;
        }
        let generation = s.host_picker.generation;
        let _ = s.tx.send(Msg::HostsChanged);
        generation
    };
    spawn_connect(state, key, id, generation);
}

fn spawn_connect(state: SharedState, key: String, id: String, generation: u64) {
    let rt = match state.lock() {
        Ok(s) => s.rt.handle().clone(),
        Err(_) => return,
    };
    rt.spawn(async move {
        match super::super::probe::connect_and_update(&state, &id, true).await {
            Ok(()) => {
                let still_open = state
                    .lock()
                    .map(|s| s.host_picker.generation == generation)
                    .unwrap_or(false);
                // 弹窗已关：连接继续留在主机栏，但不擅自把用户切走。
                if still_open {
                    activate(&state, &id, &key);
                }
            }
            Err(e) => {
                let changed = with_entry(&state, generation, &key, |c| {
                    c.status = CandidateStatus::Failed;
                    c.failure = Some(ProbeFailure {
                        stage: ProbeStage::App,
                        summary: "Connection failed",
                        detail: e.clone(),
                    });
                });
                if changed {
                    send_changed(&state);
                }
            }
        }
    });
}

/// 建连成功后接管工作区：递增代际、清空旧数据、切活动主机并启动循环。
fn activate(state: &SharedState, id: &str, key: &str) {
    let (tx, client, endpoint) = {
        let Ok(mut s) = state.lock() else {
            crate::lock::poison("host_switch::picker::activate");
            return;
        };
        let Some(rt) = s.hosts.get_mut(id) else {
            return;
        };
        let Some(client) = rt.client.clone() else {
            return;
        };
        let endpoint = rt.endpoint.clone();
        // 停止剩余候选探测：这次添加已经完成。
        s.host_picker.generation += 1;
        if let Some(c) = s.host_picker.entries.iter_mut().find(|c| c.key == key) {
            c.status = CandidateStatus::Added;
        }
        s.host_generation.fetch_add(1, Ordering::AcqRel);
        s.switching = false;
        s.reset_workspace();
        s.hosts.set_active(id);
        let _ = s.hosts.save();
        (s.tx.clone(), client, endpoint)
    };
    crate::docker::set_active(Some(client), endpoint);
    let _ = tx.send(Msg::WorkspaceCleared);
    let _ = tx.send(Msg::ActiveHostChanged(id.to_string()));
    let _ = tx.send(Msg::HostsChanged);
    let _ = tx.send(Msg::HostDialogClose);
    let state_s = state.clone();
    crate::bootstrap::spawn_initial_load(&state_s);
    crate::bootstrap::spawn_stats_interval(&state_s);
    crate::bootstrap::spawn_disk_usage_interval(&state_s);
    crate::event_watch::spawn(&state_s);
}

/// 把一条候选标成失败并通知 UI（锁已持有）。
fn mark_failed(s: &mut crate::ui_state::AppState, key: &str, summary: &'static str, detail: &str) {
    if let Some(c) = s.host_picker.entries.iter_mut().find(|c| c.key == key) {
        c.status = CandidateStatus::Failed;
        c.failure = Some(ProbeFailure {
            stage: ProbeStage::App,
            summary,
            detail: detail.to_string(),
        });
    }
    let _ = s.tx.send(Msg::HostsChanged);
}
