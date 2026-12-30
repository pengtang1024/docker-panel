//! 后台任务回传给 GUI 的消息枚举（三线程架构的唯一跨线程数据类型）。

use std::collections::HashMap;

use super::resource::{
    ContainerDetail, ContainerInfo, ImageDetail, ImageInfo, NetworkInfo, VolumeInfo,
};
use super::update;
use super::view::{SftpJobInfo, SftpUpdate, SshPromptView, TerminalUpdate, TunnelUpdate};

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
