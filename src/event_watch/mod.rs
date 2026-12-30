//! Docker 事件订阅：列表即时性的唯一来源。空闲时零请求，资源真正变化时立刻刷新。
//!
//! 纪律：
//! - 只看 `type` = container/image/network/volume；动作走**噪声黑名单**，未知动作一律刷新
//!   （漏刷才是 bug：陈旧数据没人发现；多刷只多一次 ≈170ms 的 list 调用）
//! - 400ms 合并窗口：突发启停 / compose up 只刷一遍
//! - 断流指数退避重连（1s→30s）永不放弃
//! - **连接建立即补一次全量刷新**：首次连接成功（dockerd 后起）、断流后重连成功、
//!   连续失败后成功都算。空闲流不会给我们任何事件，靠事件驱动的话列表永远补不回来。
//!
//! 不做轮询兜底：`/events` 出问题会在这里报错（`[events] stream error`），
//! 让根因暴露出来，而不是被一个定时器悄悄抹平成「最多慢 15s」。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use bollard::query_parameters::EventsOptionsBuilder;
use futures_util::StreamExt;

use crate::ui_state::SharedState;

mod debounce;
mod filter;

use debounce::Debouncer;
use filter::{backoff, is_noise, kinds_of, ConnState, WatchEnd};

/// 起一个常驻任务消费 `/events`。Docker 不可用时也在后台重试，不阻塞启动。
pub fn spawn(state: &SharedState) {
    let (rt, generation, my_gen) = {
        let Ok(s) = state.lock() else {
            crate::lock::poison("event_watch");
            return;
        };
        (
            s.rt.handle().clone(),
            s.host_generation.clone(),
            s.host_generation.load(Ordering::Acquire),
        )
    };
    let state_t = state.clone();
    rt.spawn(async move {
        let mut attempt = 0u32;
        let mut conn = ConnState::default();
        loop {
            if generation.load(Ordering::Acquire) != my_gen {
                return;
            }
            match watch(&state_t, &mut conn, &generation, my_gen).await {
                WatchEnd::Shutdown | WatchEnd::Stale => return,
                WatchEnd::Failed => {
                    conn.on_disconnected();
                    attempt = attempt.saturating_add(1);
                }
                WatchEnd::Ended => {
                    // 能建立连接就不该继承上一轮的惩罚，退避归零
                    conn.on_disconnected();
                    attempt = 0;
                }
            }
            tokio::time::sleep(backoff(attempt)).await;
        }
    });
}

/// 消费一次事件流。
///
/// 先用 `ping` 明确区分「连上了」与「连不上」——只有前者算连接建立，
/// 这正是 dockerd 后起 / 断流恢复时列表能自己补回来的关键：空闲的事件流
/// 永远不会给我们任何事件，不能靠事件驱动来发现问题。
async fn watch(
    state: &SharedState,
    conn: &mut ConnState,
    generation: &Arc<AtomicU64>,
    my_gen: u64,
) -> WatchEnd {
    if generation.load(Ordering::Acquire) != my_gen {
        return WatchEnd::Stale;
    }
    let Ok(docker) = crate::docker::connect() else {
        return WatchEnd::Failed;
    };
    if docker.ping().await.is_err() {
        eprintln!("[events] ping failed");
        return WatchEnd::Failed;
    }
    if generation.load(Ordering::Acquire) != my_gen {
        return WatchEnd::Stale;
    }
    if conn.on_connected() {
        // 断流窗口内的事件永久丢失 / 首屏可能早于 dockerd 就绪：
        // 连接建立的这一刻状态才是真相，先补一次全量刷新再消费事件。
        if let Some(mut s) = crate::lock::acquire(state, "event_watch") {
            if s.host_generation.load(Ordering::Acquire) == my_gen {
                s.refresh();
            }
        }
    }

    let mut filters = HashMap::new();
    filters.insert("type", vec!["container", "image", "network", "volume"]);
    let opts = EventsOptionsBuilder::new().filters(&filters).build();
    let mut stream = docker.events(Some(opts));
    let mut db = Debouncer::default();

    loop {
        if generation.load(Ordering::Acquire) != my_gen {
            return WatchEnd::Stale;
        }
        // 有被合并窗压住的事件时，同时等「新事件」与「窗口到期」，谁先到算谁：
        // 到期必须补刷一次，否则窗口尾部那些事件改变的状态会一直缺席到下次事件。
        let item = match db.deadline() {
            Some(deadline) => {
                let sleep = tokio::time::sleep_until(tokio::time::Instant::from_std(deadline));
                tokio::pin!(sleep);
                tokio::select! {
                    item = stream.next() => item,
                    _ = &mut sleep => {
                        let kinds = db.on_flushed(Instant::now());
                        if !shutdown(state) && generation.load(Ordering::Acquire) == my_gen {
                            if let Some(mut s) = crate::lock::acquire(state, "event_watch") {
                                if s.host_generation.load(Ordering::Acquire) == my_gen {
                                    s.refresh_kinds(kinds);
                                }
                            }
                        }
                        continue;
                    }
                }
            }
            None => stream.next().await,
        };
        let Some(item) = item else { break };
        if shutdown(state) {
            return WatchEnd::Shutdown;
        }
        if generation.load(Ordering::Acquire) != my_gen {
            return WatchEnd::Stale;
        }
        let kinds = match item {
            Ok(ev) if is_noise(&ev) => continue,
            Ok(ev) => kinds_of(&ev),
            Err(e) => {
                eprintln!("[events] stream error: {e}");
                return WatchEnd::Ended;
            }
        };
        if let Some(kinds) = db.on_event(Instant::now(), kinds) {
            if let Some(mut s) = crate::lock::acquire(state, "event_watch") {
                if s.host_generation.load(Ordering::Acquire) == my_gen {
                    s.refresh_kinds(kinds);
                }
            }
        }
    }
    WatchEnd::Ended
}

fn shutdown(state: &SharedState) -> bool {
    state
        .lock()
        .map(|s| s.shutdown.load(Ordering::Relaxed))
        .unwrap_or_else(|_| {
            crate::lock::poison("event_watch::shutdown");
            true
        })
}
