//! UI 状态 + 消息处理
//!
//! 线程模型（修死锁版）：
//! - AppState（Arc<Mutex<>>）只放**可共享**的状态：tokio runtime、tx、列表数据、query
//! - mpsc::Receiver<Msg> **不在 Mutex 内** — consumer 线程独占它
//!   → consumer 的 recv() 永远不阻塞主线程拿 state 锁
//! - 详情字段格式化见 detail_fmt.rs；consumer 泵见 consumer.rs
//!
//! impl AppState 归属规则：本系列（ui_state.rs / ui_state/*）只放**改状态 / 查状态**的方法
//! （如 new / select / refresh / cleanup_counts / apply_container_sizes）；消费 Msg、
//! 产出 DrainResult 的方法一律归 ui_update 系列（ui_update.rs / ui_update/*），不要混放。

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::runtime::Runtime;

use crate::batch::BatchState;
use crate::docker::{inspect_container, ContainerStatsSnapshot};
use crate::models::{
    ContainerDetail, ContainerInfo, ImageInfo, Msg, NetworkInfo, ResourceSort, SortField,
    VolumeInfo,
};

/// 日志窗口裁剪 + UI 日志行模型同步账（独立模块，见 ui_state/log_sync.rs）
pub mod config_io;
pub mod follow_state;
/// 日志面板状态（滚动窗口 + 跟随流账本）
pub mod log;
pub mod log_sync;
pub mod refresh;
/// 行模型代际账（per-list epoch，见 ui_state/rows_epoch.rs）
pub mod rows_epoch;
/// 自动更新状态（检查结果 / 进度 / busy）
pub mod update;
pub use log::LogState;
pub use log_sync::{LogSyncPlan, LOG_ROWS_MAX};
pub use rows_epoch::{RowsEpoch, ROWS_CONTAINERS, ROWS_IMAGES, ROWS_NETWORKS, ROWS_VOLUMES};
pub use update::UpdateState;

/// 抽屉当前展示的资源类型（决定详情区渲染哪份数据）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelKind {
    #[default]
    Container,
    Image,
    Network,
    Volume,
    /// 分组合并日志：抽屉只展示日志（没有单个容器的详情页）
    Group,
}

/// 抽屉当前选中的资源（类型 + 主键必须同生同灭）
///
/// 容器 id / 镜像 key / 网络 id / 卷名 / 分组键；`key` 为空 = 尚未选中。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Selection {
    pub kind: SelKind,
    pub key: String,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.key.is_empty()
    }
}

/// 磁盘占用采样周期：`/system/df` 要遍历卷目录 / 容器可写层（I/O 成本高），
/// 只做低频采样，绝不跟着列表刷新跑
pub const DISK_USAGE_INTERVAL: Duration = Duration::from_secs(30);

/// 后台可共享状态
/// 注意：mpsc::Receiver<Msg> 不在这里 — 它由 consumer 线程独占
pub struct AppState {
    pub rt: Runtime,
    pub tx: mpsc::Sender<Msg>,

    /// 主机配置 + 每主机运行期状态（本地 / SSH）。
    pub hosts: crate::hosts::HostRegistry,
    /// 主机切换代际：切换时递增，旧任务据此丢弃过期结果。
    pub host_generation: Arc<AtomicU64>,
    /// 正在切换主机（UI 显示连接中，禁止重复切换）。
    pub switching: bool,
    /// 添加主机弹窗的候选状态（会话态，不落盘）。
    pub host_picker: crate::host_switch::HostPicker,

    pub containers: Vec<ContainerInfo>,
    pub images: Vec<ImageInfo>,
    pub networks: Vec<NetworkInfo>,
    pub volumes: Vec<VolumeInfo>,

    /// 列表刷新是否已有任务在跑：Docker 慢时避免叠加新任务
    pub refresh_inflight: Arc<AtomicBool>,
    /// 刷新期间又来的请求（事件触发 / 手动刷新）：按资源种类记账，本轮结束立刻补跑
    pub refresh_dirty: Arc<AtomicU8>,
    pub container_query: String,
    pub image_query: String,

    // —— Phase 2 详情面板 ——
    pub detail: Option<ContainerDetail>,
    // —— 镜像详情面板 ——
    pub image_detail: Option<crate::models::ImageDetail>,
    /// 抽屉当前选中的资源（类型 + 主键）；只用 `select()` 写入
    pub sel: Selection,

    /// 镜像层数缓存（id → RootFS.Layers.len()）：列表 API 不返回层数，
    /// 首次拿到镜像列表后逐个 inspect 回填，此后仅对新增镜像补查
    pub image_layers: HashMap<String, usize>,
    /// 卷磁盘占用缓存（name → 字节）：来自低频 `/system/df`
    pub volume_sizes: HashMap<String, u64>,
    /// 容器可写层占用缓存（id → 字节）：来自低频 `/system/df?type=container`
    pub container_sizes: HashMap<String, u64>,

    // —— Phase 3 日志面板（滚动窗口 + 跟随流账本，见 ui_state/log.rs）——
    pub log: LogState,
    pub stats_prev: HashMap<String, ContainerStatsSnapshot>,

    // —— 优雅退出 —— consumer 线程定期检查这个 flag
    pub shutdown: AtomicBool,

    pub sort_field: SortField,
    pub sort_desc: bool,
    /// 行模型代际（per-list）：排序/筛选/搜索等改变行内容的操作按列表递增。
    ///
    /// consumer 在锁内建行、锁外才写 UI；这期间用户若改了条件，那批行就是按
    /// 旧条件建的，落地后列表顺序会与排序箭头打架。回调改条件时会重建行并
    /// 递增对应列表的代际，consumer 应用前比对，不一致就丢弃这批旧行。
    /// 搜索同时影响容器与镜像，但网络 / 卷不受影响（见 ui_state/rows_epoch.rs）。
    pub rows_epoch: Arc<RowsEpoch>,
    pub filter: String,
    /// 当前视图 0=容器 1=镜像 2=网络 3=卷（真值在 UI，回写 state 仅为持久化）
    pub view: i64,
    /// 主题模式 0=auto 1=light 2=dark
    pub theme: i64,
    /// 日志自动跟随
    pub log_follow: bool,
    pub batch: BatchState,
    /// 台账内联树：**收起**的分组键集合
    ///
    /// 键格式：`project:<项目名>` / `svc:<项目名>/<服务名>`。
    /// 存「收起」而不是「展开」——新出现的分组默认展开（集合里没有 = 展开）。
    ///
    /// 用户操作过的状态 —— 只由 UI 回调写，consumer 只读。
    pub compose_collapsed: BTreeSet<String>,
    /// 镜像列表排序（0=名称 1=大小 2=创建时间）
    pub sort_images: ResourceSort,
    /// 网络列表排序（0=名称 1=driver 2=子网）
    pub sort_networks: ResourceSort,
    /// 卷列表排序（0=名称 1=大小 2=挂载点）
    pub sort_volumes: ResourceSort,

    // —— 自动更新（字段见 ui_state/update.rs）——
    pub update: UpdateState,
}

impl AppState {
    /// 创建 AppState，**返回 (state, rx)**；rx 交给 consumer 线程独占
    pub fn new() -> (Arc<Mutex<Self>>, mpsc::Receiver<Msg>) {
        // 首次启动（无配置文件）用内置默认；之后以配置文件为准
        Self::with_config(config_io::load())
    }

    /// 测试构造：用内置默认配置，不读取真实用户的 `config.json`
    ///
    /// 用例不应依赖本机筛选 / 排序等偏好（例如 `"filter": "running"`），
    /// 否则同一份用例在不同机器上结果不同。
    #[cfg(test)]
    pub fn new_test() -> (Arc<Mutex<Self>>, mpsc::Receiver<Msg>) {
        Self::with_config(config_io::UiConfig::default())
    }

    /// 切换抽屉选中对象：写选中项 + 清空日志缓冲（旧对象的日志与流不属于新对象）。
    ///
    /// 这两件事必须绑在一起，调用点禁止分别写 `sel` / `clear_logs`。
    pub fn select(&mut self, kind: SelKind, key: impl Into<String>) {
        self.sel = Selection {
            kind,
            key: key.into(),
        };
        self.clear_logs();
    }

    /// 用显式 UI 配置构造
    fn with_config(cfg: config_io::UiConfig) -> (Arc<Mutex<Self>>, mpsc::Receiver<Msg>) {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");

        let sort_field = cfg.sort_field;
        let sort_desc = cfg.sort_desc;
        let filter = cfg.filter;
        let view = cfg.view;
        let theme = cfg.theme;
        let log_follow = cfg.log_follow;
        let query = cfg.query.clone();
        let compose_collapsed = cfg.compose_collapsed;
        let sort_images = cfg.sort_images;
        let sort_networks = cfg.sort_networks;
        let sort_volumes = cfg.sort_volumes;
        let check_updates = cfg.check_updates;
        let auto_install = cfg.auto_install;
        let auto_restart = cfg.auto_restart;
        let last_update_check = cfg.last_update_check;

        let (tx, rx) = mpsc::channel();
        let state = Arc::new(Mutex::new(Self {
            rt,
            tx,
            hosts: crate::hosts::HostRegistry::load(),
            host_generation: Arc::new(AtomicU64::new(0)),
            switching: false,
            host_picker: crate::host_switch::HostPicker::default(),
            containers: Vec::new(),
            images: Vec::new(),
            networks: Vec::new(),
            volumes: Vec::new(),
            refresh_inflight: Arc::new(AtomicBool::new(false)),
            refresh_dirty: Arc::new(AtomicU8::new(0)),
            container_query: query.clone(),
            image_query: query,
            detail: None,
            image_detail: None,
            sel: Selection::default(),
            image_layers: HashMap::new(),
            volume_sizes: HashMap::new(),
            container_sizes: HashMap::new(),
            log: LogState::default(),
            stats_prev: HashMap::new(),
            shutdown: AtomicBool::new(false),
            sort_field,
            sort_desc,
            rows_epoch: Arc::new(RowsEpoch::default()),
            filter,
            view,
            theme,
            log_follow,
            batch: BatchState::default(),
            compose_collapsed,
            sort_images,
            sort_networks,
            sort_volumes,
            update: UpdateState {
                check_updates,
                auto_install,
                auto_restart,
                last_update_check,
                ..UpdateState::default()
            },
        }));
        (state, rx)
    }

    /// 把当前 UI 状态写入配置文件（低频回调/退出时调用；小文件原子写）
    pub fn persist(&self) {
        config_io::save(self);
    }

    /// 当前活动主机 ID。
    pub fn active_host_id(&self) -> String {
        self.hosts.active_id().to_string()
    }

    /// 清空当前主机工作区（主机切换 / 删除活动主机时调用）。
    ///
    /// 只清「属于某台主机」的数据；主题、更新、窗口偏好等应用级状态保留。
    pub fn reset_workspace(&mut self) {
        self.containers.clear();
        self.images.clear();
        self.networks.clear();
        self.volumes.clear();
        self.detail = None;
        self.image_detail = None;
        self.sel = Selection::default();
        self.image_layers.clear();
        self.volume_sizes.clear();
        self.container_sizes.clear();
        self.stats_prev.clear();
        self.batch = BatchState::default();
        self.clear_logs();
        self.rows_epoch
            .mark(ROWS_CONTAINERS | ROWS_IMAGES | ROWS_NETWORKS | ROWS_VOLUMES);
        self.refresh_dirty.store(0, Ordering::Release);
    }

    /// 应用一批日志后归还积压计账（consumer 侧唯一递减点）
    ///
    /// 生产者按这个数字判断「UI 是否跟不上」，所以无论这批是否属于当前流都要归还。
    pub fn drain_backlog(&self, lines: u64) {
        self.log.log_backlog.fetch_sub(lines, Ordering::Relaxed);
    }

    /// 用 `/system/df` 的缓存回填容器「磁盘占用」= 可写层 + 挂载卷大小
    ///
    /// 列表接口不带 `size=1` → `ContainerInfo.size_rw` 每次刷新都是 0，必须从缓存补回
    /// （缓存里没有的容器 = 0：新容器要等下一轮 30s 采样）。
    /// 只算可写层会离谱：mysql 可写层 2MB、数据卷 39GB，用户看的显然是后者。
    /// shortcut: 多容器共享同一个卷时每容器各算一遍（底部合计重复计），
    /// 真出现共享卷再改成按卷去重分摊
    pub fn apply_container_sizes(&mut self) {
        let sizes = &self.container_sizes;
        let volumes = &self.volume_sizes;
        let image_bytes: HashMap<&str, u64> = self
            .images
            .iter()
            .map(|i| (i.id.as_str(), i.size.max(0) as u64))
            .collect();
        for c in &mut self.containers {
            let mounted: u64 = c.volumes.iter().filter_map(|v| volumes.get(v)).sum();
            // size_rw 保持「可写层」本义（/system/df?type=container 的原值）；
            // 台账显示与排序用 disk_used = 镜像 + 可写层 + 挂载卷
            c.size_rw = sizes.get(&c.id).copied().unwrap_or(0);
            let image = image_bytes.get(c.image_id.as_str()).copied().unwrap_or(0);
            c.disk_used = image + c.size_rw + mounted;
        }
    }

    /// 排序 / 筛选 / 搜索条件变更：按列表作废行模型代际。
    ///
    /// **唯一入口**——所有会改变行集合或顺序的回调都必须走这里。consumer
    /// 锁内建行、锁外上屏，应用前比对该列表的 epoch；忘了递增就会让旧条件的
    /// 行覆盖新条件的行（表现为列表顺序与排序箭头不一致）。
    pub fn rows_dirty(&mut self, mask: u8) {
        self.rows_epoch.mark(mask);
    }

    /// 触发四类资源列表刷新（锁内安全：只 spawn，不做 IO）。
    ///
    /// 上一次刷新未完成时只置脏标记：Docker 慢/无响应时不能每 tick 再叠
    /// 4 个调用（会耗尽 tokio 工作线程，数据看起来"冻住"）；脏标记让
    /// 事件触发的刷新不丢——本轮结束后立刻补跑一次。
    pub fn refresh(&mut self) {
        self.refresh_kinds(refresh::Kinds::ALL);
    }

    /// 只刷新指定资源（事件驱动路径用：容器启停不必重拉镜像 / 网络 / 卷）。
    pub fn refresh_kinds(&mut self, kinds: refresh::Kinds) {
        let generation = self.host_generation.load(Ordering::Acquire);
        refresh::spawn(
            &self.rt,
            self.tx.clone(),
            self.refresh_inflight.clone(),
            self.refresh_dirty.clone(),
            self.host_generation.clone(),
            generation,
            kinds,
        );
    }

    /// 回填尚未缓存的镜像层数（锁内 spawn，单条 Msg 批量回传）
    ///
    /// inspect 失败的镜像按 0 层写入缓存，避免每次刷新反复重试。
    pub(crate) fn request_missing_layers(&mut self) {
        let missing: Vec<String> = self
            .images
            .iter()
            .filter(|i| !self.image_layers.contains_key(&i.id))
            .map(|i| i.id.clone())
            .collect();
        if missing.is_empty() {
            return;
        }
        let tx = self.tx.clone();
        let generation = self.host_generation.clone();
        let my_gen = generation.load(Ordering::Acquire);
        self.rt.spawn(async move {
            let futs = missing.into_iter().map(|id| async move {
                let n = crate::docker::with_timeout(crate::docker::image_layer_count(&id))
                    .await
                    .unwrap_or(0);
                (id, n)
            });
            let got: Vec<(String, usize)> = futures::future::join_all(futs).await;
            if generation.load(Ordering::Acquire) == my_gen {
                let _ = tx.send(Msg::ImageLayers(got));
            }
        });
    }

    /// 请求 inspect 一个容器（供 callbacks.rs 在锁内 spawn）
    pub fn request_detail(&mut self, id: String) {
        let tx = self.tx.clone();
        let generation = self.host_generation.clone();
        let my_gen = generation.load(Ordering::Acquire);
        self.rt.spawn(async move {
            let res = crate::docker::with_timeout(inspect_container(&id)).await;
            if generation.load(Ordering::Acquire) == my_gen {
                let _ = tx.send(Msg::ContainerDetail(res));
            }
        });
    }

    /// 请求 inspect 一个镜像
    pub fn request_image_detail(&mut self, name: String) {
        let tx = self.tx.clone();
        let generation = self.host_generation.clone();
        let my_gen = generation.load(Ordering::Acquire);
        self.rt.spawn(async move {
            let res = crate::docker::with_timeout(crate::docker::inspect_image(&name)).await;
            if generation.load(Ordering::Acquire) == my_gen {
                let _ = tx.send(Msg::ImageDetail(res));
            }
        });
    }

    /// 清理弹窗各类候选数量（按当前列表估算，供弹窗 .cnt 展示）
    ///
    /// 返回 6 元组：
    ///   (stopped, dangling, unused_images, unused_net, unused_vol, keep_latest_names)
    /// - `unused_images`: 所有未被容器引用的镜像（对应 `docker image prune -a`）
    /// - `keep_latest_names`: 每个镜像名是否有 ≥2 个 tag（只有这种才需要瘦
    ///   身），所以这里返回"需要瘦身的镜像名数量"，供用户一眼看出效果
    pub fn cleanup_counts(&self) -> (usize, usize, usize, usize, usize, usize) {
        let stopped = self.containers.iter().filter(|c| !c.is_running()).count();
        let dangling = self.images.iter().filter(|i| i.dangling).count();

        // unused_images: 没被任何容器引用的镜像（镜像级，每个 ImageInfo 算 1）
        // 容器关联用 image_id（sha256:xxx digest），与 ImageInfo.id 同源
        let used_image_ids: std::collections::HashSet<&str> = self
            .containers
            .iter()
            .map(|c| c.image_id.as_str())
            .collect();
        let unused_images = self
            .images
            .iter()
            .filter(|img| !used_image_ids.contains(img.id.as_str()))
            .count();

        // 网络：bollard 不返回连接数，由容器列表反推（与卡片计数同源）
        let counts = crate::detail_fmt::network_counts(self);
        let unused_net = self
            .networks
            .iter()
            .filter(|n| !n.builtin && *counts.get(n.name.as_str()).unwrap_or(&0) == 0)
            .count();

        // 卷：无引用信息，用"匿名卷"近似可清理候选
        let anonymous_vol = self.volumes.iter().filter(|v| v.anonymous).count();

        // keep_latest: 需要瘦身的镜像名数（同一个 name 下 ≥2 个 tag）
        let mut name_tags: std::collections::HashMap<&str, usize> =
            std::collections::HashMap::new();
        for img in &self.images {
            *name_tags.entry(img.name.as_str()).or_insert(0) += img.tags.len();
        }
        let keep_latest = name_tags.values().filter(|&&n| n >= 2).count();

        (
            stopped,
            dangling,
            unused_images,
            unused_net,
            anonymous_vol,
            keep_latest,
        )
    }
}

pub type SharedState = Arc<Mutex<AppState>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_sizes_come_from_df_cache() {
        let (state, _rx) = AppState::new_test();
        let mut s = state.lock().unwrap();
        s.containers = vec![
            crate::models::ContainerInfo {
                id: "a".to_string(),
                ..Default::default()
            },
            crate::models::ContainerInfo {
                id: "b".to_string(),
                ..Default::default()
            },
        ];
        s.container_sizes.insert("a".to_string(), 4096);
        s.volume_sizes.insert("data".to_string(), 39_000);
        s.containers[0].volumes = vec!["data".to_string()];
        s.apply_container_sizes();
        // size_rw 保持可写层本义；disk_used = 镜像（测试无镜像 → 0）+ 可写层 + 挂载卷
        assert_eq!(s.containers[0].size_rw, 4096);
        assert_eq!(s.containers[0].disk_used, 4096 + 39_000);
        // 没采到的容器归零，不残留上一轮数字
        assert_eq!(s.containers[1].size_rw, 0);
        assert_eq!(s.containers[1].disk_used, 0);
    }

    #[test]
    fn follow_alive_flag_controls_idempotence() {
        let (state, _rx) = AppState::new_test();
        let mut s = state.lock().unwrap();
        assert!(!s.follow_is_alive());
        s.log.follow_active = vec![Arc::new(AtomicBool::new(true))];
        assert!(s.follow_is_alive());
        // 多路合并流：只要还有一条在跑就仍然存活
        s.log.follow_active = vec![
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(true)),
        ];
        assert!(s.follow_is_alive());
        s.log.follow_active = vec![Arc::new(AtomicBool::new(false))];
        assert!(!s.follow_is_alive());
        s.log.follow_active.clear();
        assert!(!s.follow_is_alive());
    }
}
