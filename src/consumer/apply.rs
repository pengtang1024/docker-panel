//! consumer 的 apply 编排：锁内构建快照 → 释放锁 → 锁外 invoke 灌 UI

use slint::{invoke_from_event_loop, Weak};

use crate::slint_gen::MainWindow;
use crate::ui_state::SharedState;
use crate::ui_update::DrainResult;

use super::snapshot::UiSnapshot;
use super::ui::apply_snapshot;

/// 把累计状态一次性灌给 UI（锁内只 build，锁外 invoke）
pub(super) fn apply_ui(state: &SharedState, ui_weak: &Weak<MainWindow>, pending: &mut DrainResult) {
    let res = std::mem::take(pending);
    let Ok(mut s) = state.lock() else {
        crate::lock::poison("consumer::apply_ui");
        return;
    };
    let snapshot = UiSnapshot::build(&mut s, &res);

    drop(s); // ⚠️ invoke_from_event_loop 之前必须释放锁

    let ui_w = ui_weak.clone();
    invoke_from_event_loop(move || {
        let Some(ui) = ui_w.upgrade() else { return };
        apply_snapshot(&ui, snapshot, res);
    })
    .ok();
}
