//! 锁外灌入：把锁内快照与本批 DrainResult 写到 Slint（在 UI 线程执行）

use slint::{invoke_from_event_loop, ComponentHandle, SharedString};

use crate::slint_gen::{HostsState, MainWindow, UiState, UpdateState};
use crate::ui_state::{ROWS_CONTAINERS, ROWS_IMAGES, ROWS_NETWORKS, ROWS_VOLUMES};
use crate::ui_update::{DrainResult, UiFlag};

use super::snapshot::UiSnapshot;

/// 把锁内构建好的快照 + 本批 DrainResult 灌给 UI（须在 UI 线程调用）。
pub(super) fn apply_snapshot(ui: &MainWindow, snap: UiSnapshot, res: DrainResult) {
    // loading：切换主机时先 true，首列表到达后由 ContainersChanged 置 false。
    if let Some(v) = res.loading {
        ui.global::<UiState>().set_loading(v);
    } else if res.is_set(UiFlag::ContainersChanged) {
        ui.global::<UiState>().set_loading(false);
    }
    // 主机栏 / 当前主机上下文
    let hs = ui.global::<HostsState>();
    if let Some(rows) = snap.host_rows {
        hs.set_hosts(crate::render::hosts(rows));
    }
    if let Some(rows) = snap.host_candidate_rows {
        hs.set_candidates(crate::render::host_candidates(rows));
    }
    hs.set_active_id(SharedString::from(snap.active_host_id.as_str()));
    hs.set_active_label(SharedString::from(snap.active_host_label.as_str()));
    hs.set_active_is_local(snap.active_is_local);
    if let Some(v) = res.switching {
        hs.set_switching(v);
    } else {
        hs.set_switching(snap.switching);
    }
    if let Some(v) = res.host_form_busy {
        hs.set_form_busy(v);
    }
    if let Some(ref text) = res.host_form_status {
        hs.set_form_status(SharedString::from(text.as_str()));
    }
    if let Some(ref text) = res.host_form_steps {
        hs.set_form_steps(SharedString::from(text.as_str()));
    }
    if let Some(v) = res.host_dialog_open {
        hs.set_dialog_open(v);
    }
    super::sessions::apply(ui, &res);

    if res.is_set(UiFlag::CloseDrawer) {
        ui.set_drawer_open(false);
        ui.set_log_rows(crate::render::clear_logs());
        ui.set_log_status(SharedString::from(""));
    }
    // 走 render::*（thread_local 缓存模型就地同步），只 set 变化的列表
    // 每个列表独立判定代际：变了 = 条件已被回调改过（回调已用新条件重建并
    // 应用），丢弃这批旧行以免顺序与箭头不一致
    if snap
        .rows_epoch_ref
        .unchanged(&snap.rows_snapshot, ROWS_CONTAINERS)
    {
        if let Some((rows, summary, visible)) = snap.container_ledger {
            // 台账上屏统一走 ui_apply（与回调路径同一编排点）
            crate::ui_apply::apply_container_ledger(ui, rows, summary, visible);
        }
    }
    if snap
        .rows_epoch_ref
        .unchanged(&snap.rows_snapshot, ROWS_IMAGES)
    {
        if let Some(rows) = snap.image_rows {
            ui.global::<UiState>()
                .set_image_rows(crate::render::images(rows));
        }
    }
    if snap
        .rows_epoch_ref
        .unchanged(&snap.rows_snapshot, ROWS_NETWORKS)
    {
        if let Some(rows) = snap.network_rows {
            ui.global::<UiState>()
                .set_network_rows(crate::render::networks(rows));
        }
    }
    if snap
        .rows_epoch_ref
        .unchanged(&snap.rows_snapshot, ROWS_VOLUMES)
    {
        if let Some(rows) = snap.volume_rows {
            ui.global::<UiState>()
                .set_volume_rows(crate::render::volumes(rows));
        }
    }
    if let Some(log_sync) = snap.log_sync {
        log_sync.apply(ui);
    }
    ui.global::<UiState>()
        .set_batch_count(snap.batch_count as i32);
    ui.global::<UiState>()
        .set_total_containers(snap.containers_len as i32);
    ui.global::<UiState>()
        .set_total_images(snap.images_len as i32);
    ui.global::<UiState>()
        .set_total_networks(snap.networks_len as i32);
    ui.global::<UiState>()
        .set_total_volumes(snap.volumes_len as i32);
    if let Some(v) = res.docker_ok {
        ui.global::<UiState>().set_docker_ok(v);
    }
    // 采样过期提示：连续多轮取不到 stats / 磁盘占用时才亮，恢复后自动熄灭
    if let Some(v) = res.stats_stale {
        ui.global::<UiState>().set_stats_stale(v);
    }
    if let Some(v) = res.disk_stale {
        ui.global::<UiState>().set_disk_stale(v);
    }
    // 拉取进度 / 失败原因留在拉取弹窗里
    if let Some(ref text) = res.pull_status {
        ui.set_pull_status(SharedString::from(text.as_str()));
    }
    // 清理结果回到触发它的弹窗：保持打开、切结果视图、解除 busy
    if let Some(ref text) = res.cleanup_result {
        ui.set_cleanup_open(true);
        ui.set_cleanup_busy(false);
        ui.set_cleanup_hint(SharedString::from(""));
        ui.set_cleanup_result(SharedString::from(text.as_str()));
    }
    // 浮层提示（失败原因 / 复制确认 / 更新通知）：底栏不接收操作文本
    if let Some(ref text) = res.toast_text {
        ui.global::<UiState>()
            .set_toast_text(SharedString::from(text.as_str()));
    }
    if let Some(ref text) = res.log_status {
        ui.set_log_status(SharedString::from(text.as_str()));
    }
    if let Some(ref v) = res.docker_version {
        ui.global::<UiState>()
            .set_docker_version(SharedString::from(v.as_str()));
    }
    if res.is_set(UiFlag::ResetPullBusy) {
        ui.set_pull_busy(false);
    }
    if res.is_set(UiFlag::ClosePull) {
        ui.set_pull_open(false);
    }
    if let Some(v) = snap.update_view {
        let us = ui.global::<UpdateState>();
        us.set_available(v.available);
        us.set_installable(v.installable);
        us.set_busy(v.busy);
        us.set_restart_needed(v.restart_needed);
        us.set_progress(v.progress);
        us.set_latest(SharedString::from(v.latest));
        us.set_notes(SharedString::from(v.notes));
        us.set_status(SharedString::from(v.status));
        us.set_reason(SharedString::from(v.reason));
    }
    if snap.update_check_done || snap.update_done {
        ui.global::<UpdateState>().set_checking(false);
    }
    if let Some(ref d) = snap.drawer_data {
        crate::ui_apply::apply_drawer(ui, d);
    }
    // 浮层 toast 自动消失：TOAST_DURATION 后清空。
    // 文本比对在 UI 线程里做——期间若已有新提示到达，旧定时器不覆盖新内容。
    if res.is_set(UiFlag::Toast) {
        let owned = res.toast_text.clone().unwrap_or_default();
        let rt_t = snap.rt_h;
        let ui_weak_t = ui.as_weak();
        rt_t.spawn(async move {
            tokio::time::sleep(crate::ui_apply::TOAST_DURATION).await;
            invoke_from_event_loop(move || {
                let Some(ui) = ui_weak_t.upgrade() else {
                    return;
                };
                if ui.global::<UiState>().get_toast_text().as_str() == owned {
                    ui.global::<UiState>()
                        .set_toast_text(SharedString::from(""));
                }
            })
            .ok();
        });
    }
}
