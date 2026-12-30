//! 锁内快照：按本批变化标记构建行模型 / 日志同步 / 主机栏 / 更新弹窗数据

use std::sync::Arc;

use crate::detail_fmt::DrawerData;
use crate::slint_gen::{
    ContainerRow, HostCandidateRow, HostRow, ImageRow, LedgerSummary, NetworkRow, VolumeRow,
};
use crate::ui_state::rows_epoch::RowsSnapshot;
use crate::ui_state::{AppState, RowsEpoch};
use crate::ui_update::{DrainResult, UiFlag};
use crate::update::UpdateView;

use super::log::LogSync;

/// consumer 锁内构建、锁外灌入的全部 UI 数据。
pub(super) struct UiSnapshot {
    pub(super) container_ledger: Option<(Vec<ContainerRow>, LedgerSummary, (usize, usize))>,
    pub(super) image_rows: Option<Vec<ImageRow>>,
    pub(super) network_rows: Option<Vec<NetworkRow>>,
    pub(super) volume_rows: Option<Vec<VolumeRow>>,
    pub(super) drawer_data: Option<DrawerData>,
    pub(super) log_sync: Option<LogSync>,
    pub(super) batch_count: usize,
    pub(super) containers_len: usize,
    pub(super) images_len: usize,
    pub(super) networks_len: usize,
    pub(super) volumes_len: usize,
    pub(super) rows_snapshot: RowsSnapshot,
    pub(super) rows_epoch_ref: Arc<RowsEpoch>,
    pub(super) rt_h: tokio::runtime::Handle,
    pub(super) update_check_done: bool,
    pub(super) update_done: bool,
    pub(super) update_view: Option<UpdateView>,
    pub(super) host_rows: Option<Vec<HostRow>>,
    pub(super) host_candidate_rows: Option<Vec<HostCandidateRow>>,
    pub(super) active_host_id: String,
    pub(super) active_host_label: String,
    pub(super) active_is_local: bool,
    pub(super) switching: bool,
}

impl UiSnapshot {
    /// 在持有 state 锁时调用：只做内存构建，不做 IO。
    pub(super) fn build(s: &mut AppState, res: &DrainResult) -> Self {
        // 操作完成立即刷新（只 spawn，不做 IO）
        if res.is_set(UiFlag::RefreshNow) {
            s.refresh();
        }

        // 只重建本批变化的区域：日志洪峰时其余列表一律跳过；
        // 列表之间也分开标记（一条 stats 只重建容器行，不连带重建镜像/网络/卷）
        // 容器台账：行 + 概览带同批产出（概览带的数字必须与行一致）
        let container_ledger = res
            .is_set(UiFlag::ContainersChanged)
            .then(|| crate::ui_rows::build_container_ledger(s));
        let image_rows = res
            .is_set(UiFlag::ImagesChanged)
            .then(|| crate::ui_rows::build_image_rows(s));
        let network_rows = res
            .is_set(UiFlag::NetworksChanged)
            .then(|| crate::ui_rows::build_network_rows(s));
        let volume_rows = res
            .is_set(UiFlag::VolumesChanged)
            .then(|| crate::ui_rows::build_volume_rows(s));
        // 抽屉详情含 CPU/内存/磁盘（来自列表 stats），容器 stats 变化时也要重建，
        // 但纯日志消息不触发（drawer_changed / 各列表标记都为 false）
        let drawer_data = if res.is_set(UiFlag::DrawerChanged) {
            crate::detail_fmt::build_drawer_data(s)
        } else {
            None
        };
        // 日志行同步：模型是窗口的镜像 —— 能追加就追加（已有行索引不变，
        // 可见行不必重排，是日志流不卡的关键）；窗口裁剪过前段才整体重建。
        let log_sync = if res.is_set(UiFlag::LogsChanged) {
            Some(LogSync::build(s))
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
            .then(|| crate::update::view_snapshot(s));
        // 主机栏：只在主机相关状态变化时重建
        let host_rows = res
            .is_set(UiFlag::HostsChanged)
            .then(|| crate::ui_rows::build_host_rows(s));
        let host_candidate_rows = res
            .is_set(UiFlag::HostsChanged)
            .then(|| crate::ui_rows::build_host_candidates(s));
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

        Self {
            container_ledger,
            image_rows,
            network_rows,
            volume_rows,
            drawer_data,
            log_sync,
            batch_count,
            containers_len,
            images_len,
            networks_len,
            volumes_len,
            rows_snapshot,
            rows_epoch_ref,
            rt_h,
            update_check_done,
            update_done,
            update_view,
            host_rows,
            host_candidate_rows,
            active_host_id,
            active_host_label,
            active_is_local,
            switching,
        }
    }
}
