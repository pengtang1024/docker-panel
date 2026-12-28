//! 数据结构体 + channel 消息枚举
//!
//! Msg 枚举是三线程架构里唯一跨线程传递的数据类型：
//!   tokio spawn 的异步任务 → tx.send(Msg) → mpsc channel →
//!   consumer 线程 recv()/try_recv() → drain_messages 更新 AppState →
//!   consumer drop 锁 → invoke_from_event_loop 更新 Slint Model
//!
//! 各变体发送者一览：
//!   Containers/Images     ← ui_state::refresh() spawn 的列表任务
//!                          main.rs 初始加载 spawn 的列表任务
//!   PullProgress          ← docker::pull_image 的 on_progress 闭包
//!   PullDone              ← docker::pull_image 结束时 tx.send
//!   ActionDone            ← callbacks.rs 所有操作回调 spawn 的任务
//!   CleanupDone           ← callbacks.rs cleanup_submit spawn 的任务

use std::collections::HashMap;

pub mod update;

/// 容器信息（表格一行的数据）
#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct ContainerInfo {
    /// 完整容器 ID
    pub id: String,
    /// 容器名称（去掉开头的 /）
    pub name: String,
    /// 使用的镜像名称（含 tag）
    pub image: String,
    /// 使用的镜像 ID（sha256:...，用于统计镜像关联容器数）
    pub image_id: String,
    /// 运行状态：running / exited / paused ...
    pub state: String,
    /// Docker 原始状态描述（如 "Up 2 hours"）
    pub status: String,
    /// 创建时间（unix 秒）
    pub created: i64,
    /// 端口映射文本
    pub ports: String,
    /// CPU 使用率（%）
    pub cpu_percent: f64,
    /// 内存使用量（字节）
    pub mem_usage: u64,
    /// 内存上限（字节）
    pub mem_limit: u64,
    /// 容器可写层占用（字节）：来自低频 `/system/df?type=container`，
    /// 列表接口不带 `size=1`（要遍历文件系统，且删除中的容器会 404）
    pub size_rw: u64,
    /// 台账「磁盘」列的显示与排序值（字节）= 镜像大小 + 可写层 + 挂载具名卷。
    ///
    /// 只算可写层会得到 8K / 4K 这种「看起来像坏了」的数字（无状态容器基本
    /// 不写可写层）；镜像被多个容器共享时这里各算一遍，与 `docker ps -s` 的
    /// `virtual` 列同口径——行是「这个容器占了多少」，不是全局去重账。
    pub disk_used: u64,
    /// 网络接收（字节）
    pub net_rx: u64,
    /// 网络发送（字节）
    pub net_tx: u64,
    /// compose 项目名（label `com.docker.compose.project`，非 compose 启动为 None）
    pub compose_project: Option<String>,
    /// compose 服务名（label `com.docker.compose.service`）
    pub compose_service: Option<String>,
    /// 容器连接的网络名列表（从 ContainerSummary.NetworkSettings.Networks 提取）
    pub networks: Vec<String>,
    /// 挂载的具名卷（`Mounts[].Name`）——磁盘占用要把卷的占用算进来
    pub volumes: Vec<String>,
}

impl ContainerInfo {
    /// 是否正在运行
    pub fn is_running(&self) -> bool {
        self.state == "running"
    }

    /// 短 ID（前 12 位）
    pub fn short_id(&self) -> &str {
        let len = self.id.len().min(12);
        &self.id[..len]
    }

    /// 是否「需关注」：非正常退出 / 挂死 / 暂停 / 反复重启
    ///
    /// 判定依据只用 `list_containers` 就有的字段（state + status 文本），
    /// 不额外发 inspect 请求——43 个容器逐个 inspect 的代价无法接受。
    /// Docker 的 status 形如 "Exited (137) 5 minutes ago"，退出码非 0 即异常。
    pub fn needs_attention(&self) -> bool {
        match self.state.as_str() {
            "dead" | "paused" | "restarting" | "removing" => true,
            "exited" => {
                let code = self
                    .status
                    .strip_prefix("Exited (")
                    .and_then(|s| s.split(')').next())
                    .and_then(|s| s.trim().parse::<i32>().ok());
                matches!(code, Some(c) if c != 0)
            }
            _ => false,
        }
    }
}

/// 镜像信息（卡片一行的数据）
#[derive(Debug, Clone)]
pub struct ImageInfo {
    /// 镜像 ID
    pub id: String,
    /// 镜像仓库名（无 tag 时为 `<none>`）
    pub name: String,
    /// 全部 tag（卡片多 tag 芯片：取每个 repo_tag 的最后一个 ':' 之后部分）
    pub tags: Vec<String>,
    /// 镜像大小（字节）
    pub size: i64,
    /// 创建时间（unix 秒）
    pub created: i64,
    /// 关联容器数量
    pub containers: i64,
    /// 是否为悬空镜像（dangling）
    pub dangling: bool,
}

impl ImageInfo {
    /// 短 ID（前 12 位）
    pub fn short_id(&self) -> &str {
        let len = self.id.len().min(12);
        &self.id[..len]
    }
}
/// 镜像 tag 清理策略：保留哪些 tag、删除哪些。
///
/// 规则：
///   1. "latest" 永远保留（Docker 默认拉这个）
///   2. 其余 tag 中解析语义化版本（`v3.0.4.10` → `[3,0,4,10]` 去前导 `v`/大小写 + 抽数字组）
///   3. 取数值最大的一个 tag 保留
///   4. 删除此两者之外的其它 tag
///
/// 返回 (keep_indices, remove_indices) — 都是原 slices 的下标。
pub fn tag_cleanup_indices(tags: &[String]) -> (Vec<usize>, Vec<usize>) {
    if tags.len() <= 1 {
        return (Vec::new(), Vec::new()); // 单 tag / 空 → 无清理可做
    }
    // Step 1: 分离 latest
    let mut keep: Vec<bool> = vec![false; tags.len()];
    let mut has_latest = false;
    for (i, t) in tags.iter().enumerate() {
        if t.eq_ignore_ascii_case("latest") {
            keep[i] = true;
            has_latest = true;
        }
    }

    // Step 2: 在剩余（非 latest）中找语义版本最高的
    let mut best_i: Option<usize> = None;
    let mut best_ver: Option<Vec<u64>> = None;
    for (i, t) in tags.iter().enumerate() {
        if keep[i] {
            continue;
        }
        if let Some(v) = parse_tag_version(t) {
            match best_ver {
                None => {
                    best_ver = Some(v);
                    best_i = Some(i);
                }
                Some(ref bv) => {
                    if v > *bv {
                        best_ver = Some(v);
                        best_i = Some(i);
                    }
                }
            }
        }
    }
    if let Some(i) = best_i {
        keep[i] = true;
    }

    // Step 3: 收集
    let mut keep_idx = Vec::new();
    let mut remove_idx = Vec::new();
    for (i, k) in keep.iter().enumerate() {
        if *k {
            keep_idx.push(i);
        } else {
            remove_idx.push(i);
        }
    }
    let _ = has_latest;
    (keep_idx, remove_idx)
}

/// 从 tag 字符串提取语义化版本的数字组。
/// `v3.0.4.10` → `Some(vec![3, 0, 4, 10])`
/// `20261210` → `Some(vec![20261210])`
/// `local` → `None`
pub fn parse_tag_version(tag: &str) -> Option<Vec<u64>> {
    // 去掉前导 v（大小写不敏感）
    let t = tag
        .strip_prefix('v')
        .or_else(|| tag.strip_prefix('V'))
        .unwrap_or(tag);
    let mut out = Vec::new();
    for part in t.split(|c: char| !c.is_ascii_digit()) {
        if !part.is_empty() {
            if let Ok(n) = part.parse::<u64>() {
                out.push(n);
            } else {
                return None; // 超大数字（u64 溢出）→ 放弃
            }
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// 后台任务回传给 GUI 的消息
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum Msg {
    /// 容器列表刷新结果
    Containers(Result<Vec<ContainerInfo>, String>),
    /// 镜像列表刷新结果
    Images(Result<Vec<ImageInfo>, String>),
    /// 拉取镜像进度文本
    PullProgress(String),
    /// 拉取镜像完成
    PullDone(Result<String, String>),
    /// 启动/停止/重启/删除等操作完成（操作描述, 结果）
    ActionDone(String, Result<String, String>),
    /// 清理完成
    CleanupDone(Result<String, String>),
    /// 容器 inspect 结果（详情面板）
    ContainerDetail(Result<ContainerDetail, String>),
    /// 日志流的一批行（stream_epoch, 行列表）；epoch 不匹配当前流时 consumer 直接丢弃，
    /// 避免切换容器/清空日志后队列里的旧行污染新日志。
    ///
    /// ⚠️ 必须整批投递，不能逐行发：日志洪峰可达 4 万+ 行/秒，逐行 send 会让
    /// mpsc 每行唤醒一次 consumer（惊群），实测把 CPU 打到 240%+。
    /// 整批投递把通道消息数降到 1/1000 量级。
    LogBatch(u64, Vec<String>),
    /// 日志流结束（stream_epoch）；仅当仍是当前流时清空 follow_id 并释放 cancel sender，
    /// 允许下次重新建流
    LogStreamEnded(u64),
    /// 日志流状态提示（stream_epoch, 文本）：重连中 / 已恢复 / 已停止
    LogStreamStatus(u64, String),
    /// 一轮 stats 采样结果（容器 id → 快照；delta 计算在 consumer 线程完成）
    ///
    /// 整轮打包成一条消息：逐容器单发会让卡片数值在 1~2 秒内分批阶梯跳动
    /// （用户感知为闪烁），整轮一次到达则所有卡片同帧更新。
    StatsBatch(Vec<(String, crate::docker::ContainerStatsSnapshot)>),
    /// 网络列表
    Networks(Result<Vec<NetworkInfo>, String>),
    /// 卷列表
    Volumes(Result<Vec<VolumeInfo>, String>),
    /// Docker 守护进程版本（`/version`，仅启动时查询一次）
    DockerVersion(Result<String, String>),
    /// 镜像 inspect 结果（镜像详情面板）
    ImageDetail(Result<ImageDetail, String>),
    /// 镜像层数批量回填（id → RootFS.Layers.len()；列表 API 不返回层数）
    ImageLayers(Vec<(String, usize)>),
    /// 卷磁盘占用（name → 字节数；来自 `/system/df`，低频刷新）
    VolumeSizes(HashMap<String, u64>),
    /// 容器可写层占用（id → 字节数；来自 `/system/df?type=container`，低频刷新）
    ContainerSizes(HashMap<String, u64>),
    /// stats 采样连续多轮无结果（true = CPU/内存数据已过期）。
    /// 只在跃迁时发送，避免每轮都产生一条 UI 消息。
    StatsStale(bool),
    /// `/system/df` 连续多轮失败（true = 磁盘占用数据已过期）。只在跃迁时发送。
    DiskStale(bool),
    /// 更新检查结果（manual, 是否会继续自动安装, 结果）
    ///
    /// `manual = false` 的失败必须静默；`auto_installing = true` 时后续
    /// 还会到达 UpdateProgress / UpdateDone，弹窗保持 busy。
    UpdateCheckDone(bool, bool, Result<update::UpdateInfo, String>),
    /// 更新下载 / 安装进度（0~100, 状态文案）
    UpdateProgress(i32, String),
    /// 更新安装完成（结果文案, 是否需要重启）
    UpdateDone(Result<String, String>, bool),
    /// 主机列表 / 状态 / 计数发生变化，通知 UI 重建主机栏
    HostsChanged,
    /// 活动主机切换完成（主机 ID）
    ActiveHostChanged(String),
    /// 清空当前主机工作区（切换 / 删除活动主机时）
    WorkspaceCleared,
    /// 活动主机连接失败（错误文案；保留目标主机，允许切回其它主机）
    HostSwitchFailed(String),
    /// 主机弹窗繁忙状态
    HostFormBusy(bool),
    /// 主机弹窗状态文案（测试连接 / 保存结果）
    HostFormStatus(String),
    /// 主机弹窗的五步诊断链（①SSH可达 ②认证 ③远端 docker CLI ④socket ⑤应用连接）
    HostFormSteps(String),
    /// 关闭主机弹窗
    HostDialogClose,
    /// SSH 交互认证提示：`Some` 打开/更新，`None` 关闭。
    SshPrompt(Option<SshPromptView>),
    /// SSH 终端状态/帧更新（单会话）。
    Terminal(TerminalUpdate),
    /// SFTP 目录/传输状态更新。
    Sftp(SftpUpdate),
    /// SFTP 传输队列快照。
    SftpJobs(Vec<SftpJobInfo>),
    /// 隧道规则/进程状态更新。
    Tunnel(TunnelUpdate),
}

/// 一帧终端图像（RGBA）。
#[derive(Debug, Clone, Default)]
pub struct TerminalImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// 终端 UI 快照：会话开关 / 运行态 / 标题 / 状态 + 可选新帧。
#[derive(Debug, Clone, Default)]
pub struct TerminalUpdate {
    /// 本帧所属会话；0 表示仅状态/标签快照（无活动会话）。
    pub session: u64,
    /// 结构变化时的标签列表；帧更新为 None。
    pub tabs: Option<Vec<TerminalTabInfo>>,
    pub has_session: bool,
    pub running: bool,
    pub title: String,
    pub status: String,
    pub image: Option<TerminalImage>,
    pub image_width: u32,
    pub image_height: u32,
}

/// 终端标签（会话）摘要。
#[derive(Debug, Clone, Default)]
pub struct TerminalTabInfo {
    pub id: u64,
    pub title: String,
    pub active: bool,
}

/// SFTP 远端目录项。
#[derive(Debug, Clone, Default)]
pub struct SftpEntry {
    pub name: String,
    pub size: String,
    pub modified: String,
    pub permissions: String,
    pub is_dir: bool,
}

/// SFTP UI 快照：连接/忙/路径/状态/进度 + 可选目录项列表。
#[derive(Debug, Clone, Default)]
pub struct SftpUpdate {
    pub connected: bool,
    pub busy: bool,
    pub path: String,
    pub status: String,
    pub entries: Option<Vec<SftpEntry>>,
    pub progress: i32,
    pub local_path: Option<String>,
}

/// SFTP 传输队列中的任务。
#[derive(Debug, Clone, Default)]
pub struct SftpJobInfo {
    pub id: u64,
    pub label: String,
    pub state: String,
    pub progress: i32,
    pub cancellable: bool,
}

/// 隧道规则显示行。
#[derive(Debug, Clone, Default)]
pub struct TunnelRuleInfo {
    pub id: String,
    pub host_id: String,
    pub kind: String,
    pub bind_host: String,
    pub bind_port: String,
    pub target_host: String,
    pub target_port: String,
    pub auto_start: bool,
    pub bind_text: String,
    pub target_text: String,
    pub running: bool,
    pub status: String,
}

/// 隧道 UI 快照：规则列表 + 状态文案。
#[derive(Debug, Clone, Default)]
pub struct TunnelUpdate {
    pub rules: Option<Vec<TunnelRuleInfo>>,
    pub status: String,
}

/// SSH 交互提示的显示数据（密码/口令/2FA 输入；后续也用于主机密钥确认）。
#[derive(Debug, Clone, Default)]
pub struct SshPromptView {
    pub title: String,
    pub message: String,
    pub detail: String,
    pub input_label: String,
    pub confirm_label: String,
    pub cancel_label: String,
    pub show_input: bool,
    pub mask_input: bool,
}

/// inspect_container 结果的精简版本——只取 UI 详情面板需要的字段
#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct ContainerDetail {
    pub id: String,
    pub name: String,
    pub image: String,
    pub image_id: String,
    pub created: String,
    pub state: String,
    pub status: String,
    pub pid: i64,
    pub exit_code: i64,
    /// 重启次数（inspect.restart_count）
    pub restarts: i64,
    pub started_at: String,
    pub finished_at: String,
    pub ports: Vec<String>,
    pub mounts: Vec<String>,
    pub env: Vec<String>,
    pub labels: Vec<(String, String)>,
    pub command: String,
    pub working_dir: String,
    pub entrypoint: String,
    pub restart_policy: String,
    pub log_path: String,
    pub network_mode: String,
    pub networks: Vec<String>,
}

/// 网络列表简化视图（网络卡片 / 详情用）
#[derive(Debug, Clone)]
pub struct NetworkInfo {
    pub id: String,
    pub short_id: String,
    pub name: String,
    pub driver: String,
    pub scope: String,
    /// 第一个 IPAM 子网（无则为空）
    pub subnet: String,
    /// 第一个 IPAM 网关（无则为空）
    pub gateway: String,
    /// 是否 Docker 内置网络（bridge / host / none）
    pub builtin: bool,
}

/// 卷列表简化视图（卷卡片 / 详情用）
#[derive(Debug, Clone)]
pub struct VolumeInfo {
    pub name: String,
    pub driver: String,
    pub mountpoint: String,
    /// 创建时间（Docker 原始 RFC3339 文本，未启用 time/chrono feature 时为字符串）
    pub created: String,
    /// 是否匿名卷（64 位小写十六进制名启发式判定）
    pub anonymous: bool,
}

/// inspect_image 结果的精简版本——只取 UI 镜像详情面板需要的字段
#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct ImageDetail {
    pub id: String,
    pub short_id: String,
    pub repo_tags: String, // join(", ") 后的 "name:tag, name2:tag2"
    pub repo_digests: String,
    pub created: String,
    pub author: String,
    pub size: String, // 格式化后的大小
    /// 层数（RootFS.Layers.len()）
    pub layers: usize,
    pub os: String,
    pub architecture: String,
    pub entrypoint: String,
    pub cmd: String,
    pub working_dir: String,
    pub labels: String,        // join("\n") 多行 key=value
    pub env: String,           // join("\n") 多行 KEY=VALUE
    pub exposed_ports: String, // join(", ")
    pub volumes: String,       // join(", ")
}

/// 资源列表（镜像 / 网络 / 卷）的排序状态（**每个视图独立**）
///
/// 字段下标的含义随视图而定：
/// - 镜像：0=名称 1=大小 2=创建时间
/// - 网络：0=名称 1=driver 2=子网
/// - 卷：  0=名称 1=大小 2=挂载点
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResourceSort {
    /// 排序列下标
    pub field: u8,
    /// 是否降序
    pub desc: bool,
}

impl ResourceSort {
    /// 打包编码：低 3 位 = 列下标（掩码 `0b111`）
    pub const SORT_FIELD_MASK: i64 = 0b111;
    /// 打包编码：第 3 位 = 降序标记
    pub const SORT_DESC_BIT: i64 = 0b1000;
    /// 合法列下标上界（三个视图都是 0..=2）
    pub const SORT_FIELD_MAX: u8 = 2;

    /// 点表头：换列用新列（同方向规则与容器台账一致：默认降序），
    /// 同列重复点击则翻转方向。
    pub fn pick(&mut self, field: u8) {
        self.desc = self.field != field || !self.desc;
        self.field = field;
    }

    /// 打包成 UI 传值（低 3 位=列下标，第 3 位=降序标记）
    ///
    /// 解码在 Slint 侧 `ui/list-area.slint` 的 `SortCodec`：
    /// `Math.mod(v, 8)` 等价于 `SORT_FIELD_MASK`，`v >= 8` 等价于 `SORT_DESC_BIT`。
    /// 改编码必须两边同步。
    pub fn to_ui(self) -> i32 {
        self.field as i32
            + if self.desc {
                Self::SORT_DESC_BIT as i32
            } else {
                0
            }
    }

    /// 打包进配置文件（同 to_ui 的编码，见 `config::AppConfig::save`）
    pub fn to_config(self) -> i64 {
        self.to_ui() as i64
    }

    /// 配置值 → 排序状态（列下标越界 / 负数一律回落默认：0 列升序）
    pub fn from_config(v: i64) -> Self {
        if v < 0 {
            return Self::default();
        }
        let field = (v & Self::SORT_FIELD_MASK) as u8;
        if field > Self::SORT_FIELD_MAX {
            return Self::default();
        }
        Self {
            field,
            desc: v & Self::SORT_DESC_BIT != 0,
        }
    }
}

#[cfg(test)]
mod tests;

/// 容器列表排序字段——点击表头切换
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortField {
    #[default]
    /// 按 compose_project → compose_service 分组排序（默认）
    Group,
    /// 按名称
    Name,
    /// 按运行状态（running 在前）
    Status,
    /// 按 CPU 使用率
    Cpu,
    /// 按内存使用
    Mem,
    /// 按磁盘读写总量
    Disk,
}

impl SortField {
    /// Slint UI 索引：0=Name 1=Cpu 2=Mem 3=Disk 4=Status（Group 归到 Name）
    pub fn to_ui_index(self) -> i64 {
        match self {
            SortField::Name | SortField::Group => 0,
            SortField::Cpu => 1,
            SortField::Mem => 2,
            SortField::Disk => 3,
            SortField::Status => 4,
        }
    }

    /// 配置文件索引：比 UI 多一个 -1=Group（首次启动的默认分组视图）
    pub fn to_config_index(self) -> i64 {
        match self {
            SortField::Group => -1,
            other => other.to_ui_index(),
        }
    }

    /// 配置索引 → 排序字段（-1=Group，越界回落 Group）
    pub fn from_config_index(i: i64) -> SortField {
        match i {
            -1 => SortField::Group,
            other => SortField::from_ui_index(other),
        }
    }

    /// UI 索引 → 排序字段（越界回落 Name）
    pub fn from_ui_index(i: i64) -> SortField {
        match i {
            1 => SortField::Cpu,
            2 => SortField::Mem,
            3 => SortField::Disk,
            4 => SortField::Status,
            _ => SortField::Name,
        }
    }
}
