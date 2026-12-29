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

use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::Instant;

use slint::{invoke_from_event_loop, ModelRc, SharedString, VecModel, Weak};

use crate::models::Msg;
use crate::slint_gen::*;
use crate::ui_state::{
    LogSyncPlan, SharedState, ROWS_CONTAINERS, ROWS_IMAGES, ROWS_NETWORKS, ROWS_VOLUMES,
};
use crate::ui_update::{DrainResult, UiFlag};

mod throttle;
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

/// 把累计状态一次性灌给 UI（锁内只 build，锁外 invoke）
fn apply_ui(state: &SharedState, ui_weak: &Weak<MainWindow>, pending: &mut DrainResult) {
    let res = std::mem::take(pending);
    let Ok(mut s) = state.lock() else {
        crate::lock::poison("consumer::apply_ui");
        return;
    };

    // 操作完成立即刷新（只 spawn，不做 IO）
    if res.is_set(UiFlag::RefreshNow) {
        s.refresh();
    }

    // 只重建本批变化的区域：日志洪峰时其余列表一律跳过；
    // 列表之间也分开标记（一条 stats 只重建容器行，不连带重建镜像/网络/卷）
    // 容器台账：行 + 概览带同批产出（概览带的数字必须与行一致）
    let container_ledger = res
        .is_set(UiFlag::ContainersChanged)
        .then(|| crate::ui_rows::build_container_ledger(&s));
    let image_rows = res
        .is_set(UiFlag::ImagesChanged)
        .then(|| crate::ui_rows::build_image_rows(&s));
    let network_rows = res
        .is_set(UiFlag::NetworksChanged)
        .then(|| crate::ui_rows::build_network_rows(&s));
    let volume_rows = res
        .is_set(UiFlag::VolumesChanged)
        .then(|| crate::ui_rows::build_volume_rows(&s));
    // 抽屉详情含 CPU/内存/磁盘（来自列表 stats），容器 stats 变化时也要重建，
    // 但纯日志消息不触发（drawer_changed / 各列表标记都为 false）
    let drawer_data = if res.is_set(UiFlag::DrawerChanged) {
        crate::detail_fmt::build_drawer_data(&s)
    } else {
        None
    };
    // 日志行同步：模型是窗口的镜像 —— 能追加就追加（已有行索引不变，
    // 可见行不必重排，是日志流不卡的关键）；窗口裁剪过前段才整体重建。
    let log_sync = if res.is_set(UiFlag::LogsChanged) {
        let epoch = s.log.log_epoch.load(Ordering::Acquire);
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
        s.commit_log_sync();
        Some((action, s.log.log_epoch.clone(), epoch))
    } else {
        None
    };

    let batch_count = if res.is_set(UiFlag::ContainersChanged) {
        let live: Vec<String> = s.containers.iter().map(|c| c.id.clone()).collect();
        s.batch.purge_dead(live)
    } else {
        s.batch.selected_ids.len()
    };
    let containers_len = s.containers.len();
    let images_len = s.images.len();
    let networks_len = s.networks.len();
    let volumes_len = s.volumes.len();
    // 行模型代际（per-list）：排序/筛选/搜索变更时回调会重建行并递增对应列表
    // 的代际。这批行是锁内按当时条件建的，锁外才写 UI —— 期间条件若被改过，
    // 落地就会让列表顺序与排序箭头打架，故应用前逐列表比对，不一致就丢弃。
    // 搜索只作废容器 + 镜像；网络 / 卷的合法批次继续上屏。
    let rows_snapshot = s.rows_epoch.snapshot();
    let rows_epoch_ref = s.rows_epoch.clone();
    let rt_h = s.rt.handle().clone();
    // 更新弹窗：检查完成 / 进度 / 安装完成时取一次快照（锁内只读，锁外灌 UI）
    let update_check_done = res.is_set(UiFlag::UpdateCheckDone);
    let update_done = res.is_set(UiFlag::UpdateDone);
    let update_view = (update_check_done || res.is_set(UiFlag::UpdateProgress) || update_done)
        .then(|| crate::update::view_snapshot(&s));
    // 主机栏：只在主机相关状态变化时重建
    let host_rows = res
        .is_set(UiFlag::HostsChanged)
        .then(|| crate::ui_rows::build_host_rows(&s));
    let host_candidate_rows = res
        .is_set(UiFlag::HostsChanged)
        .then(|| crate::ui_rows::build_host_candidates(&s));
    let active_host_id = s.hosts.active_id().to_string();
    let active_host_label = s
        .hosts
        .get(&active_host_id)
        .map(|h| h.config.label.clone())
        .unwrap_or_default();
    let active_is_local = s
        .hosts
        .get(&active_host_id)
        .map(|h| h.config.kind == crate::hosts::HostKind::Local)
        .unwrap_or(true);
    let switching = s.switching;

    drop(s); // ⚠️ invoke_from_event_loop 之前必须释放锁

    let ui_w = ui_weak.clone();
    let ui_w_for_toast = ui_w.clone();
    invoke_from_event_loop(move || {
        let Some(ui) = ui_w.upgrade() else { return };
        // loading：切换主机时先 true，首列表到达后由 ContainersChanged 置 false。
        if let Some(v) = res.loading {
            ui.global::<UiState>().set_loading(v);
        } else if res.is_set(UiFlag::ContainersChanged) {
            ui.global::<UiState>().set_loading(false);
        }
        // 主机栏 / 当前主机上下文
        let hs = ui.global::<HostsState>();
        if let Some(rows) = host_rows {
            hs.set_hosts(crate::render::hosts(rows));
        }
        if let Some(rows) = host_candidate_rows {
            hs.set_candidates(crate::render::host_candidates(rows));
        }
        hs.set_active_id(SharedString::from(active_host_id.as_str()));
        hs.set_active_label(SharedString::from(active_host_label.as_str()));
        hs.set_active_is_local(active_is_local);
        if let Some(v) = res.switching {
            hs.set_switching(v);
        } else {
            hs.set_switching(switching);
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
        if let Some(view) = res.ssh_prompt.as_ref() {
            let ps = ui.global::<SshPromptState>();
            ps.set_title(SharedString::from(view.title.as_str()));
            ps.set_message(SharedString::from(view.message.as_str()));
            ps.set_detail(SharedString::from(view.detail.as_str()));
            ps.set_input_label(SharedString::from(view.input_label.as_str()));
            ps.set_confirm_label(SharedString::from(view.confirm_label.as_str()));
            ps.set_cancel_label(SharedString::from(view.cancel_label.as_str()));
            ps.set_show_input(view.show_input);
            ps.set_mask_input(view.mask_input);
            ps.set_input(SharedString::from(""));
            ps.set_open(true);
        }
        if res.ssh_prompt_close == Some(true) {
            let ps = ui.global::<SshPromptState>();
            ps.set_open(false);
            ps.set_input(SharedString::from(""));
        }
        if let Some(update) = res.terminal.as_ref() {
            let ts = ui.global::<TerminalState>();
            if let Some(tabs) = update.tabs.as_ref() {
                let rows: Vec<TerminalTabRow> = tabs
                    .iter()
                    .map(|tab| TerminalTabRow {
                        id: tab.id as i32,
                        title: SharedString::from(tab.title.as_str()),
                        active: tab.active,
                    })
                    .collect();
                ts.set_tabs(ModelRc::from(Rc::new(VecModel::from(rows))));
                ts.set_active_session(update.session as i32);
            }
            if update.tabs.is_some() || update.session as i32 == ts.get_active_session() {
                ts.set_has_session(update.has_session);
                ts.set_running(update.running);
                ts.set_title(SharedString::from(update.title.as_str()));
                ts.set_status(SharedString::from(update.status.as_str()));
                if let Some(image) = update.image.as_ref() {
                    let buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                        &image.rgba,
                        image.width,
                        image.height,
                    );
                    ts.set_screen(slint::Image::from_rgba8(buffer));
                }
                ts.set_image_width(update.image_width as i32);
                ts.set_image_height(update.image_height as i32);
            }
        }
        if let Some(update) = res.sftp.as_ref() {
            let ss = ui.global::<SftpState>();
            ss.set_connected(update.connected);
            ss.set_busy(update.busy);
            ss.set_path(SharedString::from(update.path.as_str()));
            ss.set_status(SharedString::from(update.status.as_str()));
            ss.set_progress(update.progress);
            if let Some(local_path) = update.local_path.as_ref() {
                ss.set_local_path(SharedString::from(local_path.as_str()));
            }
            if let Some(entries) = update.entries.as_ref() {
                let rows: Vec<SftpEntryRow> = entries
                    .iter()
                    .map(|entry| SftpEntryRow {
                        name: SharedString::from(entry.name.as_str()),
                        size: SharedString::from(entry.size.as_str()),
                        modified: SharedString::from(entry.modified.as_str()),
                        permissions: SharedString::from(entry.permissions.as_str()),
                        is_dir: entry.is_dir,
                    })
                    .collect();
                ss.set_entries(ModelRc::from(Rc::new(VecModel::from(rows))));
                ss.set_selected(SharedString::from(""));
                ss.set_selected_is_dir(false);
            }
        }
        if let Some(jobs) = res.sftp_jobs.as_ref() {
            let ss = ui.global::<SftpState>();
            let rows: Vec<SftpJobRow> = jobs
                .iter()
                .map(|job| SftpJobRow {
                    id: job.id as i32,
                    label: SharedString::from(job.label.as_str()),
                    state: SharedString::from(job.state.as_str()),
                    progress: job.progress,
                    cancellable: job.cancellable,
                })
                .collect();
            ss.set_jobs(ModelRc::from(Rc::new(VecModel::from(rows))));
        }
        if let Some(update) = res.tunnel.as_ref() {
            let ts = ui.global::<TunnelState>();
            ts.set_status(SharedString::from(update.status.as_str()));
            if let Some(rules) = update.rules.as_ref() {
                let rows: Vec<TunnelRow> = rules
                    .iter()
                    .map(|rule| TunnelRow {
                        id: SharedString::from(rule.id.as_str()),
                        host_id: SharedString::from(rule.host_id.as_str()),
                        kind: SharedString::from(rule.kind.as_str()),
                        bind_host: SharedString::from(rule.bind_host.as_str()),
                        bind_port: SharedString::from(rule.bind_port.as_str()),
                        target_host: SharedString::from(rule.target_host.as_str()),
                        target_port: SharedString::from(rule.target_port.as_str()),
                        auto_start: rule.auto_start,
                        bind_text: SharedString::from(rule.bind_text.as_str()),
                        target_text: SharedString::from(rule.target_text.as_str()),
                        running: rule.running,
                        status: SharedString::from(rule.status.as_str()),
                    })
                    .collect();
                ts.set_rules(ModelRc::from(Rc::new(VecModel::from(rows))));
            }
        }
        if res.is_set(UiFlag::CloseDrawer) {
            ui.set_drawer_open(false);
            ui.set_log_rows(crate::render::clear_logs());
            ui.set_log_status(SharedString::from(""));
        }
        // 走 render::*（thread_local 缓存模型就地同步），只 set 变化的列表
        // 每个列表独立判定代际：变了 = 条件已被回调改过（回调已用新条件重建并
        // 应用），丢弃这批旧行以免顺序与箭头不一致
        if rows_epoch_ref.unchanged(&rows_snapshot, ROWS_CONTAINERS) {
            if let Some((rows, summary, visible)) = container_ledger {
                // 台账上屏统一走 ui_apply（与回调路径同一编排点）
                crate::ui_apply::apply_container_ledger(&ui, rows, summary, visible);
            }
        }
        if rows_epoch_ref.unchanged(&rows_snapshot, ROWS_IMAGES) {
            if let Some(rows) = image_rows {
                ui.global::<UiState>()
                    .set_image_rows(crate::render::images(rows));
            }
        }
        if rows_epoch_ref.unchanged(&rows_snapshot, ROWS_NETWORKS) {
            if let Some(rows) = network_rows {
                ui.global::<UiState>()
                    .set_network_rows(crate::render::networks(rows));
            }
        }
        if rows_epoch_ref.unchanged(&rows_snapshot, ROWS_VOLUMES) {
            if let Some(rows) = volume_rows {
                ui.global::<UiState>()
                    .set_volume_rows(crate::render::volumes(rows));
            }
        }
        if let Some((action, epoch_ref, epoch)) = log_sync {
            // 构建增量后 UI 线程可能已经 Clear/切容器；epoch 变了就丢弃旧行
            if epoch_ref.load(Ordering::Acquire) == epoch {
                ui.set_log_rows(crate::render::logs_sync(action));
            }
        }
        ui.global::<UiState>().set_batch_count(batch_count as i32);
        ui.global::<UiState>()
            .set_total_containers(containers_len as i32);
        ui.global::<UiState>().set_total_images(images_len as i32);
        ui.global::<UiState>()
            .set_total_networks(networks_len as i32);
        ui.global::<UiState>().set_total_volumes(volumes_len as i32);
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
        if let Some(v) = update_view {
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
        if update_check_done || update_done {
            ui.global::<UpdateState>().set_checking(false);
        }
        if let Some(ref d) = drawer_data {
            crate::ui_apply::apply_drawer(&ui, d);
        }
        // 浮层 toast 自动消失：TOAST_DURATION 后清空。
        // 文本比对在 UI 线程里做——期间若已有新提示到达，旧定时器不覆盖新内容。
        if res.is_set(UiFlag::Toast) {
            let owned = res.toast_text.clone().unwrap_or_default();
            let rt_t = rt_h;
            let ui_weak_t = ui_w_for_toast;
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
    })
    .ok();
}
