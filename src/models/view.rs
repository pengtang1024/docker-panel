//! UI 快照 DTO：终端 / SFTP / 隧道 / SSH 交互提示（Msg 负载）。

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
