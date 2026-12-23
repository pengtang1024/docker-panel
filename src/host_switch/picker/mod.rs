//! 添加主机弹窗的候选状态机（会话态，不落盘）。
//!
//! 生命周期：打开弹窗 → 读取 `~/.ssh/config` 别名 → 标记已添加的主机 →
//! 并发探测（解析 + SSH 预检）→ 每行独立更新状态。每次打开 / 关闭都递增
//! `generation`，在途结果按代际丢弃；探测只做展示，真正添加走 bollard 建连。
//!
//! 按职责拆分：`probe` 负责发现与探测队列，`add` 负责添加 / 重试 / 打开。

mod add;
mod probe;

pub use add::candidate_action;
pub use probe::{cancel, open};

use crate::hosts::{ProbeFailure, RemoteInfo};
use crate::ui_state::SharedState;

/// 探测并发上限：同时只握两条 SSH。
pub(crate) const PROBE_CONCURRENCY: usize = 2;
/// 打开弹窗时自动探测的候选上限，避免一次拉起几十条 SSH。
pub(crate) const AUTO_PROBE_MAX: usize = 20;
/// 远端 Docker socket 默认值（SSH 主机通常就是它）。
pub(crate) const DEFAULT_SOCKET: &str = "/var/run/docker.sock";

/// 候选行状态码（与 Slint 侧 `HostCandidateRow.status` 约定一致）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CandidateStatus {
    /// 待探测
    #[default]
    Idle,
    /// 探测中
    Probing,
    /// 可用
    Ready,
    /// 探测或连接失败
    Failed,
    /// 正在添加 / 建连
    Adding,
    /// 已加入主机栏
    Added,
}

impl CandidateStatus {
    pub fn code(self) -> i32 {
        match self {
            Self::Idle => 0,
            Self::Probing => 1,
            Self::Ready => 2,
            Self::Failed => 3,
            Self::Adding => 4,
            Self::Added => 5,
        }
    }
}

/// 一条 ssh config 候选。
#[derive(Clone, Debug)]
pub struct Candidate {
    pub alias: String,
    /// `ssh -G` 解析出的 `user@host:port`。
    pub target: String,
    /// ProxyJump 展示值（可能为空）。
    pub proxy: String,
    pub status: CandidateStatus,
    pub info: Option<RemoteInfo>,
    pub failure: Option<ProbeFailure>,
    /// 已加入主机栏时的主机 ID。
    pub host_id: Option<String>,
}

impl Candidate {
    pub(crate) fn new(alias: String, host_id: Option<String>) -> Self {
        Self {
            alias,
            target: String::new(),
            proxy: String::new(),
            status: if host_id.is_some() {
                CandidateStatus::Added
            } else {
                CandidateStatus::Idle
            },
            info: None,
            failure: None,
            host_id,
        }
    }
}

/// 弹窗候选状态。挂在 `AppState` 上，属于会话态。
#[derive(Default)]
pub struct HostPicker {
    pub generation: u64,
    pub entries: Vec<Candidate>,
}

/// 在代际仍有效时修改一条候选，返回是否命中。
pub(crate) fn with_entry(
    state: &SharedState,
    generation: u64,
    alias: &str,
    f: impl FnOnce(&mut Candidate),
) -> bool {
    let Ok(mut s) = state.lock() else {
        crate::lock::poison("host_switch::picker::with_entry");
        return false;
    };
    if s.host_picker.generation != generation {
        return false;
    }
    let Some(c) = s.host_picker.entries.iter_mut().find(|c| c.alias == alias) else {
        return false;
    };
    f(c);
    true
}

/// 通知 consumer 重建主机栏 / 候选模型。
pub(crate) fn send_changed(state: &SharedState) {
    if let Ok(s) = state.lock() {
        let _ = s.tx.send(crate::models::Msg::HostsChanged);
    }
}
