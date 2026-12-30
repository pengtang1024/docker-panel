//! 日志行同步账：过滤分支 + epoch 快照；锁内构建、UI 线程按 epoch 落地

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use slint::SharedString;

use crate::slint_gen::{LogRow, MainWindow};
use crate::ui_state::{AppState, LogSyncPlan};

/// 锁内算好的日志模型同步动作；epoch 用于上屏前丢弃过期批次。
pub(super) struct LogSync {
    action: crate::render::LogModelSync,
    epoch_ref: Arc<AtomicU64>,
    epoch: u64,
    matches: i32,
    total: i32,
}

impl LogSync {
    /// 在持有 state 锁时调用：构建日志模型动作并推进同步账。
    pub(super) fn build(s: &mut AppState) -> Self {
        let epoch = s.log.log_epoch.load(Ordering::Acquire);
        let total = s.log.logs.len() as i32;
        let (action, matches) = if s.log.filter.trim().is_empty() {
            let action = match s.log_sync_plan() {
                LogSyncPlan::Append { from } => {
                    let rows: Vec<LogRow> = s.log.logs[from..]
                        .iter()
                        .map(|l| LogRow {
                            text: SharedString::from(l.as_str()),
                        })
                        .collect();
                    crate::render::LogModelSync::Append(rows)
                }
                LogSyncPlan::Reset => {
                    let rows: Vec<LogRow> = s
                        .log
                        .logs
                        .iter()
                        .map(|l| LogRow {
                            text: SharedString::from(l.as_str()),
                        })
                        .collect();
                    crate::render::LogModelSync::Reset(rows)
                }
            };
            (action, total)
        } else {
            // 过滤激活：显示模型不再镜像窗口，每批都按过滤结果整体重建；
            // 日志窗口与游标不受影响。同步账仍推进到窗口位置，清过滤时由回调重建。
            let rows = crate::render::filtered_log_rows(&s.log.logs, &s.log.filter);
            let matches = rows.len() as i32;
            (crate::render::LogModelSync::Reset(rows), matches)
        };
        s.commit_log_sync();
        Self {
            action,
            epoch_ref: s.log.log_epoch.clone(),
            epoch,
            matches,
            total,
        }
    }

    /// 在 UI 线程调用：epoch 未变才把日志行与计数写入 UI。
    pub(super) fn apply(self, ui: &MainWindow) {
        // 构建增量后 UI 线程可能已经 Clear/切容器/改过滤；epoch 变了就丢弃旧行
        if self.epoch_ref.load(Ordering::Acquire) == self.epoch {
            ui.set_log_rows(crate::render::logs_sync(self.action));
            ui.set_log_matches(self.matches);
            ui.set_log_total(self.total);
        }
    }
}
