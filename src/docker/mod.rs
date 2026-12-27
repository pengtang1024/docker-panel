//! bollard 封装层——所有 Docker API 调用的唯一入口
//!
//! 约定：
//! - **共享单例客户端**：`Docker` 内部是 `Arc<Transport>`（hyper 连接池），
//!   clone 极廉价且共享池 → 全进程只建一次客户端（本机 unix / 远端 ssh 由
//!   `connection` 按 DOCKER_HOST scheme 分流），之后每次调用都拿缓存实例的 clone，
//!   hyper 池跨调用复用连接。
//!   此前「每次调用新建连接」会让每 3s 刷新建 4 个客户端、每 6s stats 每容器
//!   再建 1 个（11 容器 = 每分钟 ~110 个），且用完即弃、连接池零复用。
//! - 所有 pub 函数都是 async，由上层 tokio runtime 在后台线程执行
//! - 错误统一转中文 `String` 上抛，UI 层直接当浮层提示 / 弹窗状态文案用
//!
//! 分层：
//!   containers.rs     → 容器列表 + CRUD
//!   container_detail.rs → 容器详情 inspect + 存活性探针 probe
//!   images.rs         → 镜像列表 + 拉取 + 删除（拉取含进度回调）
//!   log_types.rs      → 日志流类型 / 错误分类 / 退避策略（纯类型）
//!   logs.rs           → 日志流读取（把 Docker 日志搬成 Msg）
//!   system.rs         → prune 清理
//!
//! ⚠️ 性能契约（R10 惯例）：`connect()` 是进程级单例（OnceLock + clone），
//! 禁止在调用点自行 `connect_*` 新建客户端——那样会绕开共享连接池，
//! 每次调用都重连。目标 scheme 只在这里解析一次。

use std::future::Future;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};
use std::time::Duration;

use bollard::{Docker, API_DEFAULT_VERSION};

pub(crate) mod connection;
pub(crate) mod container_detail;
mod containers;
mod image_details;
mod images;
pub(crate) mod log_batch;
pub(crate) mod log_ts;
pub(crate) mod log_types;
mod logs;
mod netvol;
pub(crate) mod raw_http;
mod stats;
mod system;

pub use container_detail::{inspect_container, log_driver, probe_container, ContainerReach};
pub use containers::{
    list_containers, remove_container, restart_container, start_container, stop_container,
};
pub use image_details::inspect_image;
pub use images::{
    attach_container_refs, image_layer_count, list_images_raw, pull_image, remove_image,
    remove_image_tag,
};
pub use log_types::{
    retry_delay, LogStreamEnd, IDLE_RETRY_DELAY, KEEPALIVE_INTERVAL, LOG_IDLE_TIMEOUT,
};
pub use logs::follow_logs;
pub use netvol::{
    container_sizes, list_networks, list_volumes, remove_network, remove_volume, volume_sizes,
};
pub use stats::{compute_cpu_delta, sample_all, ContainerStatsSnapshot};
pub use system::{cleanup, version};

/// 单次 Docker API 调用上限：守护进程无响应时不能让后台任务无限挂起，
/// 否则各采样/刷新 interval 会反复叠加任务，最终把 tokio 工作线程耗尽
///（表现为列表/日志停止更新，看起来像"卡死"）。
pub const CALL_TIMEOUT: Duration = Duration::from_secs(10);

/// bollard 客户端自身的连接池读写超时（秒，与 bollard `DEFAULT_TIMEOUT` 同值）。
/// 与 `CALL_TIMEOUT` 不同：后者是单次 API 调用的上限，前者是底层连接保活参数。
const TRANSPORT_TIMEOUT_SECS: u64 = 120;

/// 给任意 Docker 调用套统一超时（仅用于可重试的列表/采样/inspect）。
pub async fn with_timeout<T>(fut: impl Future<Output = Result<T, String>>) -> Result<T, String> {
    match tokio::time::timeout(CALL_TIMEOUT, fut).await {
        Ok(res) => res,
        Err(_) => Err(crate::i18n::t("Docker API timeout")),
    }
}

/// 共享 Docker 客户端（进程级单例）。
///
/// `Docker` 是 `Arc<Transport>` 包裹的 hyper 客户端：clone 只复制 Arc，
/// 连接池由所有 clone 共享 → 列表刷新 / stats 采样 / inspect 复用同一批连接。
/// 目标由 `connection::resolve_target()` 按 DOCKER_HOST scheme 决定（unix / ssh）。
static DOCKER: OnceLock<Result<Docker, String>> = OnceLock::new();

/// 当前活动主机的客户端与传输目标。GUI 多主机切换时由 `host_switch` 更新；
/// 未设置时回退到旧的 DOCKER_HOST 解析路径（兼容 CLI / 单元测试）。
static ACTIVE_CLIENT: RwLock<Option<Docker>> = RwLock::new(None);
static ACTIVE_TARGET: RwLock<Option<ActiveTarget>> = RwLock::new(None);

/// SSH 主机的传输参数（供 raw_http 的 `docker system dial-stdio` 使用）。
#[derive(Clone, Debug)]
pub struct SshEndpoint {
    pub destination: String,
    pub port: u16,
    pub identity_file: String,
    pub remote_socket: String,
    pub connect_timeout_secs: u64,
    /// 该主机的 per-host ssh config 片段（`ssh -F`）。
    pub config_file: Option<PathBuf>,
}

/// 当前活动主机的传输方式。
#[derive(Clone, Debug)]
pub enum ActiveTarget {
    Unix(PathBuf),
    Ssh(SshEndpoint),
}

/// 切换当前活动主机的 Docker 客户端与传输目标。
pub fn set_active(client: Option<Docker>, target: Option<ActiveTarget>) {
    if let Ok(mut c) = ACTIVE_CLIENT.write() {
        *c = client;
    }
    if let Ok(mut t) = ACTIVE_TARGET.write() {
        *t = target;
    }
}

/// 当前活动主机的 unix socket（本机 / 旧版 ssh 转发时存在）。
pub fn active_socket_path() -> Option<PathBuf> {
    ACTIVE_TARGET.read().ok().and_then(|t| match t.as_ref() {
        Some(ActiveTarget::Unix(path)) => Some(path.clone()),
        _ => None,
    })
}

/// 当前活动主机的 SSH 传输参数（bollard 走 dial-stdio 时没有本地 socket）。
pub fn active_ssh() -> Option<SshEndpoint> {
    ACTIVE_TARGET.read().ok().and_then(|t| match t.as_ref() {
        Some(ActiveTarget::Ssh(ssh)) => Some(ssh.clone()),
        _ => None,
    })
}

/// 本机 Docker socket 路径：显式 `DOCKER_HOST=unix://` 或默认 `/var/run/docker.sock`。
pub fn local_socket_path() -> PathBuf {
    match connection::resolve_target() {
        Ok(connection::Target::Unix {
            explicit_socket: Some(path),
        }) => path,
        _ => PathBuf::from("/var/run/docker.sock"),
    }
}

/// 建立 Docker 连接。优先返回当前活动主机；未设置活动主机时回退到
/// `DOCKER_HOST` 旧路径（保持 CLI/测试兼容）。
pub fn connect() -> Result<Docker, String> {
    if let Ok(active) = ACTIVE_CLIENT.read() {
        if let Some(client) = active.as_ref() {
            return Ok(client.clone());
        }
    }
    legacy_connect()
}

fn legacy_connect() -> Result<Docker, String> {
    match DOCKER.get_or_init(|| {
        let target = connection::resolve_target()?;
        let result = match target {
            connection::Target::Unix { explicit_socket } => match explicit_socket {
                None => Docker::connect_with_unix_defaults(),
                Some(path) => {
                    let p = path.to_string_lossy();
                    Docker::connect_with_unix(&p, TRANSPORT_TIMEOUT_SECS, API_DEFAULT_VERSION)
                }
            },
            connection::Target::Ssh { host, keypair } => Docker::connect_with_ssh(
                &format!("ssh://{host}"),
                TRANSPORT_TIMEOUT_SECS,
                API_DEFAULT_VERSION,
                keypair.map(|p| p.to_string_lossy().into_owned()),
            ),
        };
        result.map_err(|e| crate::i18n::trf("Failed to connect to Docker: {0}", &[&e.to_string()]))
    }) {
        Ok(d) => Ok(d.clone()),
        Err(e) => Err(e.clone()),
    }
}
