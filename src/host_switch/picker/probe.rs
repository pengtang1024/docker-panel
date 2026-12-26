//! 候选发现与自动探测队列。
//!
//! 打开弹窗时枚举候选主机（`~/.ssh/config` 别名 + known_hosts / per-IP 私钥里
//! 自动发现的 IP），然后按并发上限逐个「解析生效值 → SSH 预检 + 远端 docker
//! info」。所有结果都先比对代际，弹窗已关闭或已重开时直接丢弃。

use std::sync::Arc;

use crate::hosts::{self, ProbeFailure, ProbeStage};
use crate::ui_state::SharedState;

use super::{
    send_changed, with_entry, with_picker, CandidateStatus, AUTO_PROBE_MAX, DEFAULT_SOCKET,
    PROBE_CONCURRENCY,
};

/// 打开弹窗：发现候选、标记已添加的主机、启动并发探测。
pub fn open(state: &SharedState) {
    let discovered = match hosts::discover_hosts() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("[hosts] cannot discover ssh hosts: {e}");
            Vec::new()
        }
    };
    let generation = {
        let Ok(mut s) = state.lock() else {
            crate::lock::poison("host_switch::picker::open");
            return;
        };
        let mtime = super::config_mtime();
        let existing: Vec<(String, String)> = s
            .hosts
            .iter()
            .filter_map(|h| {
                h.config
                    .ssh
                    .as_ref()
                    .map(|ssh| (ssh.destination.to_ascii_lowercase(), h.config.id.clone()))
            })
            .collect();
        s.host_picker.generation += 1;
        let generation = s.host_picker.generation;
        s.host_picker.config_mtime = mtime;
        // 60s 内且 ssh 配置未变化的候选直接复用上次结果，不再拉起 SSH。
        let entries: Vec<super::Candidate> = discovered
            .into_iter()
            .map(|host| {
                let host_id = existing
                    .iter()
                    .find(|(dest, _)| dest == &host.destination.to_ascii_lowercase())
                    .map(|(_, id)| id.clone());
                match s
                    .host_picker
                    .cache
                    .get(&host.key)
                    .filter(|cached| cached.fresh(mtime))
                {
                    Some(cached) => super::Candidate::from_cache(host, host_id, cached),
                    None => super::Candidate::from_host(host, host_id),
                }
            })
            .collect();
        s.host_picker.entries = entries;
        generation
    };
    send_changed(state);
    spawn_probes(state.clone(), generation);
}

/// 手动刷新：清空缓存后重新发现 / 探测（弹窗保持打开）。
pub fn refresh(state: &SharedState) {
    if let Ok(mut s) = state.lock() {
        s.host_picker.cache.clear();
    }
    open(state);
}

/// 关闭弹窗：递增代际，在途探测结果全部作废。
pub fn cancel(state: &SharedState) {
    if let Ok(mut s) = state.lock() {
        s.host_picker.generation += 1;
    }
}

/// 重新探测一条失败 / 待检测的候选。
pub(super) fn reprobe(state: SharedState, key: &str) {
    let generation = {
        let Ok(mut s) = state.lock() else {
            return;
        };
        let generation = s.host_picker.generation;
        if let Some(c) = s.host_picker.entries.iter_mut().find(|c| c.key == key) {
            if matches!(c.status, CandidateStatus::Idle | CandidateStatus::Failed) {
                c.status = CandidateStatus::Idle;
            }
        }
        generation
    };
    spawn_probes(state, generation);
}

/// 为所有待探测候选起任务；并发上限由信号量保证。
fn spawn_probes(state: SharedState, generation: u64) {
    let rt = match state.lock() {
        Ok(s) => s.rt.handle().clone(),
        Err(_) => {
            crate::lock::poison("host_switch::picker::spawn_probes");
            return;
        }
    };
    rt.spawn(async move {
        let keys: Vec<String> = {
            let Ok(s) = state.lock() else { return };
            if s.host_picker.generation != generation {
                return;
            }
            s.host_picker
                .entries
                .iter()
                .filter(|c| c.status == CandidateStatus::Idle)
                .take(AUTO_PROBE_MAX)
                .map(|c| c.key.clone())
                .collect()
        };
        let sem = Arc::new(tokio::sync::Semaphore::new(PROBE_CONCURRENCY));
        for key in keys {
            let Ok(permit) = sem.clone().acquire_owned().await else {
                break;
            };
            let state_t = state.clone();
            tokio::spawn(async move {
                let _permit = permit;
                probe_one(&state_t, generation, &key).await;
            });
        }
    });
}

/// 单条候选：解析 → 预检。任一步失败都只写这一行。
async fn probe_one(state: &SharedState, generation: u64, key: &str) {
    // 候选的 ssh 目标与私钥必须从条目里取：自动发现的主机目标可能是 `root@IP`。
    let (destination, identity_file) = {
        let Ok(mut s) = state.lock() else {
            return;
        };
        if s.host_picker.generation != generation {
            return;
        }
        let Some(c) = s.host_picker.entries.iter_mut().find(|c| c.key == key) else {
            return;
        };
        c.status = CandidateStatus::Probing;
        (c.destination.clone(), c.identity_file.clone())
    };
    send_changed(state);

    let resolve_target = destination.clone();
    let resolved = tokio::task::spawn_blocking(move || hosts::resolve_ssh(&resolve_target)).await;
    let resolved = match resolved {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => {
            finish_failure(
                state,
                generation,
                key,
                ProbeFailure {
                    stage: ProbeStage::Ssh,
                    summary: "Host unreachable",
                    detail: e,
                },
            );
            return;
        }
        Err(_) => {
            finish_failure(
                state,
                generation,
                key,
                ProbeFailure {
                    stage: ProbeStage::Ssh,
                    summary: "Host unreachable",
                    detail: "SSH resolution task failed".into(),
                },
            );
            return;
        }
    };

    let target = resolved.target();
    let proxy = resolved.proxy();
    if !with_entry(state, generation, key, |c| {
        c.target = target;
        c.proxy = proxy;
    }) {
        return;
    }
    send_changed(state);

    let probed = tokio::task::spawn_blocking(move || {
        hosts::probe_ssh_with_identity(&destination, DEFAULT_SOCKET, &identity_file)
    })
    .await;
    match probed {
        Ok(Ok(info)) => finish_ready(state, generation, key, info),
        Ok(Err(failure)) => finish_failure(state, generation, key, failure),
        Err(_) => finish_failure(
            state,
            generation,
            key,
            ProbeFailure {
                stage: ProbeStage::App,
                summary: "Application connection failed",
                detail: "SSH probe task failed".into(),
            },
        ),
    }
}

fn finish_ready(state: &SharedState, generation: u64, key: &str, info: hosts::RemoteInfo) {
    let changed = with_picker(state, generation, |p| {
        let mtime = p.config_mtime;
        let mut snapshot = None;
        if let Some(c) = p.entries.iter_mut().find(|c| c.key == key) {
            if c.status != CandidateStatus::Added {
                c.status = CandidateStatus::Ready;
                c.info = Some(info.clone());
                c.failure = None;
            }
            snapshot = Some((c.target.clone(), c.proxy.clone()));
        }
        if let Some((target, proxy)) = snapshot {
            p.cache.insert(
                key.to_string(),
                super::CachedProbe {
                    config_mtime: mtime,
                    at: std::time::Instant::now(),
                    target,
                    proxy,
                    info: Some(info),
                    failure: None,
                },
            );
        }
    });
    if changed {
        send_changed(state);
    }
}

fn finish_failure(state: &SharedState, generation: u64, key: &str, failure: ProbeFailure) {
    let changed = with_picker(state, generation, |p| {
        let mtime = p.config_mtime;
        let mut snapshot = None;
        if let Some(c) = p.entries.iter_mut().find(|c| c.key == key) {
            if c.status != CandidateStatus::Added {
                c.status = CandidateStatus::Failed;
                c.failure = Some(failure.clone());
            }
            snapshot = Some((c.target.clone(), c.proxy.clone()));
        }
        if let Some((target, proxy)) = snapshot {
            p.cache.insert(
                key.to_string(),
                super::CachedProbe {
                    config_mtime: mtime,
                    at: std::time::Instant::now(),
                    target,
                    proxy,
                    info: None,
                    failure: Some(failure),
                },
            );
        }
    });
    if changed {
        send_changed(state);
    }
}
