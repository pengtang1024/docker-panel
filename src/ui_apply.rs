//! UI 属性灌入辅助函数
//!
//! consumer 的 `invoke_from_event_loop` 闭包会调这些，
//! 把锁外拿到的数据一次性 set 到 Slint 属性。

use std::time::Duration;

use crate::detail_fmt::DrawerData;
use crate::slint_gen::{ContainerRow, LedgerSummary, MainWindow, UiState};
use crate::ui_state::SharedState;
use slint::{ComponentHandle, SharedString};

/// 浮层提示的停留时长：到期后清空 `UiState.toast_text`（不写底栏）
pub const TOAST_DURATION: Duration = Duration::from_millis(2500);

/// 把抽屉内容灌入 Drawer（行列表走 render 缓存模型，避免重建 Repeater）
pub fn apply_drawer(ui: &MainWindow, d: &DrawerData) {
    ui.set_drawer_title(SharedString::from(d.title.as_str()));
    ui.set_drawer_sub(SharedString::from(d.sub.as_str()));
    ui.set_drawer_tabs(d.tabs_visible);
    let detail = crate::render::detail_rows(d.detail.clone());
    let env = crate::render::env_rows(d.env.clone());
    ui.set_detail_rows(detail);
    ui.set_env_rows(env);
    // 镜像多 tag 清理区 —— None 时显式清零，避免切抽屉残留上一次的清理区
    match &d.tag_cleanup {
        Some(tc) => {
            ui.set_drawer_tag_cleanup_show(true);
            ui.set_drawer_tag_cleanup_hint(SharedString::from(tc.hint.as_str()));
            ui.set_drawer_tag_cleanup_name(SharedString::from(tc.image_name.as_str()));
            ui.set_drawer_tag_cleanup_remove(SharedString::from(tc.remove_tags.join(",")));
        }
        None => {
            ui.set_drawer_tag_cleanup_show(false);
            ui.set_drawer_tag_cleanup_hint(SharedString::from(""));
            ui.set_drawer_tag_cleanup_name(SharedString::from(""));
            ui.set_drawer_tag_cleanup_remove(SharedString::from(""));
        }
    }
}

/// 台账上屏的**唯一编排点**：行模型 + 概览带 + 筛选芯片计数同批写入。
///
/// consumer（epoch 校验通过后）与 UI 回调（排序 / 筛选 / 搜索 / 分组展开）
/// 共用这一处，避免多点各写一遍导致概览带数字与行数脱节。
/// epoch 判定留在 consumer 侧——这里只负责把已建好的行灌进 UI。
pub fn apply_container_ledger(
    ui: &MainWindow,
    rows: Vec<ContainerRow>,
    summary: LedgerSummary,
    visible: (usize, usize),
) {
    ui.global::<UiState>()
        .set_container_rows(crate::render::containers(rows));
    ui.global::<UiState>().set_ledger_summary(summary);
    // 筛选栏芯片计数：可见容器集合的分布（与台账行数同口径）
    ui.global::<UiState>().set_chip_total(visible.0 as i32);
    ui.global::<UiState>().set_chip_running(visible.1 as i32);
}

/// UI 线程内按当前 AppState 立即重建四个资源列表（搜索/筛选/排序回调的即时反馈）。
/// 网络/卷不一定与容器同批刷新，不主动重建则过滤永不生效。
pub fn refresh_lists_now(ui: &MainWindow, s: &crate::ui_state::AppState) {
    // 台账行与概览带同批产出：概览带数字口径 = 当前**可见**的容器集合
    let (rows, summary, visible) = crate::ui_rows::build_container_ledger(s);
    apply_container_ledger(ui, rows, summary, visible);
    ui.global::<UiState>()
        .set_image_rows(crate::render::images(crate::ui_rows::build_image_rows(s)));
    ui.global::<UiState>()
        .set_network_rows(crate::render::networks(crate::ui_rows::build_network_rows(
            s,
        )));
    ui.global::<UiState>()
        .set_volume_rows(crate::render::volumes(crate::ui_rows::build_volume_rows(s)));
}

/// 抽屉打开协议（UI 部分）：打开抽屉并复位 Tab / 合并日志模式。
///
/// 「选中资源 → 打开抽屉」的回调统一走这里：三个属性漏写任一项，
/// 抽屉就会带着上一个对象的 Tab 或 log_only 模式显示。
pub fn open_drawer(ui: &MainWindow, tab: i32, log_only: bool) {
    ui.set_drawer_open(true);
    ui.set_drawer_tab(tab);
    ui.set_drawer_log_only(log_only);
}

/// 清空整个日志面板（日志行 + 状态提示）。
///
/// 切换选中资源（容器 / 镜像 / 网络 / 卷）或按 Clear 时调用：
/// 日志上下文已经变了，旧行与旧提示都不再属于当前对象。
pub fn clear_log_panel(ui: &MainWindow) {
    ui.set_log_rows(crate::render::clear_logs());
    ui.set_log_status(SharedString::from(""));
    ui.set_log_matches(0);
    ui.set_log_total(0);
}

/// 只清空状态提示，保留日志内容。
///
/// 同一容器重建日志流时调用：流是新的，没有「正在重连」之类的历史状态，
/// 但已缓冲的日志内容仍然有效。
pub fn clear_log_status(ui: &MainWindow) {
    ui.set_log_status(SharedString::from(""));
}

/// 浮层提示：写入操作结果，`TOAST_DURATION` 后自动清空。
///
/// 与 consumer 的 toast 语义一致，用于「回调直接写 UI」的场景
/// （复制日志 / 清空日志 / 复制字段值 / 分组内无运行成员）—— 这些动作不走
/// Msg 通道。**不写底栏**：底栏只显示稳定连接状态，操作文本一律走右下角浮层。
pub fn toast(ui: &MainWindow, state: &SharedState, text: &str) {
    ui.global::<UiState>()
        .set_toast_text(SharedString::from(text));
    let rt = {
        let Ok(s) = state.lock() else {
            crate::lock::poison("ui_apply");
            return;
        };
        s.rt.handle().clone()
    };
    let ui_w = ui.as_weak();
    let owned = text.to_string();
    rt.spawn(async move {
        tokio::time::sleep(TOAST_DURATION).await;
        slint::invoke_from_event_loop(move || {
            let Some(ui) = ui_w.upgrade() else { return };
            // 期间被别的消息改过（如新的操作结果 / 错误）就不覆盖
            if ui.global::<UiState>().get_toast_text().as_str() == owned {
                ui.global::<UiState>()
                    .set_toast_text(SharedString::from(""));
            }
        })
        .ok();
    });
}
