//! consumer 线程 —— UI 更新泵
//!
//! mpsc::Receiver<Msg> 由本线程**独占**（不进 Mutex）：
//! recv_timeout 在锁外阻塞，主线程永远不会被卡住。
//!
//! 收到 Msg → 分批 lock state 更新数据 → drop 锁 → 节流后 invoke_from_event_loop
//! 让主线程 set Slint Model（两阶段铁律）。
//!
//! ⚠️ 日志洪峰防护（卡死修复）：
//!  1. 单次 drain 最多 MAX_DRAIN_BATCH 条，避免长时间持锁阻塞 UI 回调；
//!  2. UI 最多每 UI_MIN_INTERVAL 应用一次，把上千次 invoke 合并成每秒 ~8 次；
//!  3. 只重建本批真正变化的区域（日志洪峰不再重算容器/镜像/网络/卷/抽屉）。
//!
//! 按职责拆分：`apply` 编排锁内快照与锁外 invoke；`snapshot` 在锁内构建；
//! `ui` / `sessions` 负责 UI 线程灌入；`log` 负责日志同步账与过滤分支；
//! `throttle` 负责三档节流窗口。

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::Instant;

use slint::Weak;

use crate::models::Msg;
use crate::slint_gen::MainWindow;
use crate::ui_state::SharedState;
use crate::ui_update::DrainResult;

mod apply;
mod log;
mod sessions;
mod snapshot;
mod throttle;
mod ui;

use apply::apply_ui;
use throttle::{apply_interval, poll_timeout, UI_MIN_INTERVAL};

/// 单次持锁最多消费的消息数（防止无界 drain 长时间占锁）
const MAX_DRAIN_BATCH: usize = 2048;

/// 启动 consumer 线程，返回 join handle（优雅退出时 join）
pub fn spawn(state: SharedState, rx: Receiver<Msg>, ui: Weak<MainWindow>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let mut pending = DrainResult::default();
        let mut last_apply = Instant::now() - UI_MIN_INTERVAL;

        loop {
            // 锁外阻塞！超时后检查 shutdown；空闲时也用于 flush pending
            // 纯日志批用 250ms 窗口，其余 UI 变化仍 120ms
            let wait = poll_timeout(
                pending.has_ui_changes(),
                apply_interval(&pending),
                last_apply.elapsed(),
            );
            let first = match rx.recv_timeout(wait) {
                Ok(msg) => Some(msg),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            };

            // 有积压就分批消费；每批释放锁，UI 线程的点击/搜索回调不会被饿死
            let mut first = first;
            loop {
                let res = {
                    let Ok(mut s) = state.lock() else {
                        crate::lock::poison("consumer::run");
                        return;
                    };
                    s.drain_messages(&rx, first.take(), MAX_DRAIN_BATCH)
                };
                pending.merge(res);
                if pending.shutdown {
                    return;
                }
                if !pending.has_more {
                    break;
                }
                if last_apply.elapsed() >= apply_interval(&pending) {
                    break;
                }
            }

            // 节流应用：洪峰中多批状态更新合并成一次 UI invoke
            if pending.has_ui_changes() && last_apply.elapsed() >= apply_interval(&pending) {
                apply_ui(&state, &ui, &mut pending);
                last_apply = Instant::now();
            }
        }
    })
}
