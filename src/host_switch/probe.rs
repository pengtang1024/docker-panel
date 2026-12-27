//! 非活动主机的后台探测与按需建连。
//!
//! 活动主机的数据由正常刷新驱动；这里只维护其余主机的状态点与 `运行中/总数`，
//! 30s 一轮、并发上限 2，任何一台失败只写自己的状态。

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use crate::hosts::{self, HostStatus};
use crate::i18n::t;
use crate::models::Msg;
use crate::ui_state::SharedState;

use super::{send_msg, CONNECT_LOCK};

/// 后台探测并发上限（同时只握两条 SSH）。
static PROBE_SEMAPHORE: std::sync::OnceLock<Arc<tokio::sync::Semaphore>> =
    std::sync::OnceLock::new();

/// 连接（或复用）一台非活动主机，并刷新其状态/计数。用于新增主机与后台探测。
pub(super) async fn connect_and_update(
    state: &SharedState,
    id: &str,
    allow_ui: bool,
) -> Result<(), String> {
    let _guard = CONNECT_LOCK.lock().await;
    let (config, already) = {
        let Ok(s) = state.lock() else {
            return Err(t("State lock failed"));
        };
        let Some(rt) = s.hosts.get(id) else {
            return Err(t("Host not found"));
        };
        if rt.client.is_some() || rt.status == HostStatus::Connecting {
            (None, true)
        } else {
            (Some(rt.config.clone()), false)
        }
    };
    if already {
        return Ok(());
    }
    let config = config.ok_or_else(|| t("Host not found"))?;
    {
        if let Ok(mut s) = state.lock() {
            s.hosts
                .set_status(id, HostStatus::Connecting, String::new());
        }
    }
    send_msg(state, Msg::HostsChanged);

    let res = hosts::connect_runtime_with_prompt(&config, allow_ui).await;
    let connected = match res {
        Ok(c) => c,
        Err(e) => {
            if let Ok(mut s) = state.lock() {
                if let Some(rt) = s.hosts.get_mut(id) {
                    rt.client = None;
                    rt.endpoint = None;
                }
                s.hosts.set_status(id, HostStatus::Error, e.clone());
            }
            send_msg(state, Msg::HostsChanged);
            return Err(e);
        }
    };
    let client = connected.client.clone();
    {
        let Ok(mut s) = state.lock() else {
            return Err(t("State lock failed"));
        };
        let Some(rt) = s.hosts.get_mut(id) else {
            return Ok(());
        };
        rt.client = Some(connected.client);
        rt.endpoint = Some(connected.endpoint);
        rt.status = HostStatus::Connected;
        rt.last_error.clear();
    }
    send_msg(state, Msg::HostsChanged);
    match hosts::probe(&client).await {
        Ok(probe) => {
            if let Ok(mut s) = state.lock() {
                s.hosts.set_probe(id, &probe);
            }
            send_msg(state, Msg::HostsChanged);
            Ok(())
        }
        Err(e) => {
            if let Ok(mut s) = state.lock() {
                s.hosts.set_status(id, HostStatus::Error, e.clone());
            }
            send_msg(state, Msg::HostsChanged);
            Err(e)
        }
    }
}

/// 后台主机探测：活动主机由正常刷新驱动，这里主要维护非活动主机的状态与计数。
pub(super) fn spawn_probe_loop(state: &SharedState) {
    let state_s = state.clone();
    let rt = match state_s.lock() {
        Ok(s) => s.rt.handle().clone(),
        Err(_) => return,
    };
    rt.spawn(async move {
        let sem = PROBE_SEMAPHORE
            .get_or_init(|| Arc::new(tokio::sync::Semaphore::new(2)))
            .clone();
        let mut tick = tokio::time::interval(Duration::from_secs(30));
        loop {
            tick.tick().await;
            let (shutdown, ids) = match state_s.lock() {
                Ok(s) => (
                    s.shutdown.load(Ordering::Relaxed),
                    s.hosts
                        .iter()
                        .filter(|h| h.config.enabled)
                        .map(|h| h.config.id.clone())
                        .collect::<Vec<_>>(),
                ),
                Err(_) => break,
            };
            if shutdown {
                break;
            }
            for id in ids {
                let Ok(permit) = sem.clone().acquire_owned().await else {
                    break;
                };
                let st = state_s.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    probe_one(&st, &id).await;
                });
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
        }
    });
}

/// 主机菜单的「重新探测」：有现成 client 就直接 `info`，否则建连再探测。
pub fn reprobe_host(state: SharedState, id: String) {
    let (client, active) = match state.lock() {
        Ok(s) => (
            s.hosts.get(&id).and_then(|h| h.client.clone()),
            s.hosts.active_id() == id,
        ),
        Err(_) => {
            crate::lock::poison("host_switch::reprobe_host");
            return;
        }
    };
    let rt = match state.lock() {
        Ok(s) => s.rt.handle().clone(),
        Err(_) => return,
    };
    let Some(client) = client else {
        rt.spawn(async move {
            let _ = connect_and_update(&state, &id, true).await;
        });
        return;
    };
    // 立即给主机栏一个「检测中」反馈：probe 可能受远端超时影响。
    if let Ok(mut s) = state.lock() {
        s.hosts
            .set_status(&id, HostStatus::Connecting, String::new());
        let _ = s.tx.send(Msg::HostsChanged);
    }
    rt.spawn(async move {
        let result = hosts::probe(&client).await;
        if let Ok(mut s) = state.lock() {
            match result {
                Ok(probe) => {
                    s.hosts.set_probe(&id, &probe);
                    if active {
                        s.hosts
                            .set_status(&id, HostStatus::Connected, String::new());
                    }
                }
                Err(e) => {
                    s.hosts.set_status(&id, HostStatus::Error, e);
                }
            }
            let _ = s.tx.send(Msg::HostsChanged);
        }
    });
}

async fn probe_one(state: &SharedState, id: &str) {
    let (client, skip) = {
        let Ok(s) = state.lock() else {
            return;
        };
        if s.switching && s.hosts.active_id() == id {
            (None, true)
        } else {
            let rt = s.hosts.get(id);
            let skip = rt.is_none_or(|r| r.status == HostStatus::Connecting);
            (rt.and_then(|r| r.client.clone()), skip)
        }
    };
    if skip {
        return;
    }
    let Some(client) = client else {
        let _ = connect_and_update(state, id, false).await;
        return;
    };
    match hosts::probe(&client).await {
        Ok(probe) => {
            let changed = state
                .lock()
                .map(|mut s| s.hosts.set_probe(id, &probe))
                .unwrap_or(false);
            if changed {
                send_msg(state, Msg::HostsChanged);
            }
        }
        Err(e) => {
            let changed = state
                .lock()
                .map(|mut s| s.hosts.set_status(id, HostStatus::Error, e))
                .unwrap_or(false);
            if changed {
                send_msg(state, Msg::HostsChanged);
            }
        }
    }
}
