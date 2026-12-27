//! 添加主机弹窗的候选状态机（会话态，不落盘）。
//!
//! 生命周期：打开弹窗 → 从 `~/.ssh/config` 枚举别名候选
//! → 标记已添加的主机 → 并发探测（解析 + SSH 预检）→ 每行独立更新状态。
//! 每次打开 / 关闭都递增 `generation`，在途结果按代际丢弃；探测只做展示，
//! 真正添加走 bollard 建连。
//!
//! 按职责拆分：`probe` 负责发现与探测队列，`add` 负责添加 / 重试 / 打开。

mod add;
mod probe;

pub use add::candidate_action;
pub use probe::{cancel, open, refresh};

use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime};

use crate::hosts::{ProbeFailure, ProbeStage, RemoteInfo};
use crate::ui_state::SharedState;

/// 探测并发上限：同时只握两条 SSH。
pub(crate) const PROBE_CONCURRENCY: usize = 2;
/// 打开弹窗时自动探测的候选上限，避免一次拉起几十条 SSH。
pub(crate) const AUTO_PROBE_MAX: usize = 20;
/// 远端 Docker socket 默认值（SSH 主机通常就是它）。
pub(crate) const DEFAULT_SOCKET: &str = "/var/run/docker.sock";
/// 候选探测结果缓存有效期：60s 内重复打开弹窗直接复用。
pub(crate) const CACHE_TTL: Duration = Duration::from_secs(60);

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
    /// 预检在认证 / 主机密钥阶段失败：可交互连接（askpass / 指纹确认）
    NeedsAuth,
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
            Self::NeedsAuth => 6,
        }
    }

    /// 预检失败是否属于可交互补齐的认证 / 主机密钥阶段。
    pub(crate) fn from_failure(failure: &ProbeFailure) -> Self {
        if matches!(failure.stage, ProbeStage::Auth | ProbeStage::HostKey) {
            Self::NeedsAuth
        } else {
            Self::Failed
        }
    }
}

/// 一条候选主机（`~/.ssh/config` 里的具体别名）。
#[derive(Clone, Debug)]
pub struct Candidate {
    /// 候选 / 缓存唯一键（不展示；形如 `alias:<别名>`）。
    pub key: String,
    /// 展示名：ssh config 别名。
    pub alias: String,
    /// 实际 ssh 目标：ssh config 别名（点击候选行回填表单、写入 hosts.json）。
    pub destination: String,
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
    pub(crate) fn from_alias(alias: String, host_id: Option<String>) -> Self {
        let key = format!("alias:{alias}");
        Self {
            key,
            destination: alias.clone(),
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

    /// 用缓存结果还原一行：已添加的主机只回填目标摘要，不覆盖 Added。
    pub(crate) fn from_cache(alias: String, host_id: Option<String>, cached: &CachedProbe) -> Self {
        let already_added = host_id.is_some();
        let mut c = Self::from_alias(alias, host_id);
        c.target = cached.target.clone();
        c.proxy = cached.proxy.clone();
        if !already_added {
            if let Some(info) = cached.info.clone() {
                c.status = CandidateStatus::Ready;
                c.info = Some(info);
            } else if let Some(failure) = cached.failure.clone() {
                c.status = CandidateStatus::from_failure(&failure);
                c.failure = Some(failure);
            }
        }
        c
    }
}

/// 一次探测的缓存快照（按 [`Candidate::key`] 存）。ssh 配置 mtime 变化或超过
/// [`CACHE_TTL`] 即失效。
#[derive(Clone, Debug)]
pub struct CachedProbe {
    pub config_mtime: Option<SystemTime>,
    pub at: Instant,
    pub target: String,
    pub proxy: String,
    pub info: Option<RemoteInfo>,
    pub failure: Option<ProbeFailure>,
}

impl CachedProbe {
    pub(crate) fn fresh(&self, mtime: Option<SystemTime>) -> bool {
        self.config_mtime == mtime && self.at.elapsed() < CACHE_TTL
    }
}

/// 弹窗候选状态。挂在 `AppState` 上，属于会话态。
#[derive(Default)]
pub struct HostPicker {
    pub generation: u64,
    pub entries: Vec<Candidate>,
    pub cache: HashMap<String, CachedProbe>,
    /// 本次打开时 ssh config 的修改时间（缓存失效判定）。
    pub config_mtime: Option<SystemTime>,
}

/// 当前 ssh config 的修改时间；文件不存在或不可读时为 None。
pub(crate) fn config_mtime() -> Option<SystemTime> {
    crate::hosts::ssh_config_path()?
        .metadata()
        .ok()?
        .modified()
        .ok()
}

/// 在代际仍有效时按候选键修改一条候选，返回是否命中。
pub(crate) fn with_entry(
    state: &SharedState,
    generation: u64,
    key: &str,
    f: impl FnOnce(&mut Candidate),
) -> bool {
    let Ok(mut s) = state.lock() else {
        crate::lock::poison("host_switch::picker::with_entry");
        return false;
    };
    if s.host_picker.generation != generation {
        return false;
    }
    let Some(c) = s.host_picker.entries.iter_mut().find(|c| c.key == key) else {
        return false;
    };
    f(c);
    true
}

/// 在代际仍有效时修改整个候选状态（含缓存）。
pub(crate) fn with_picker(
    state: &SharedState,
    generation: u64,
    f: impl FnOnce(&mut HostPicker),
) -> bool {
    let Ok(mut s) = state.lock() else {
        crate::lock::poison("host_switch::picker::with_picker");
        return false;
    };
    if s.host_picker.generation != generation {
        return false;
    }
    f(&mut s.host_picker);
    true
}

/// 通知 consumer 重建主机栏 / 候选模型。
pub(crate) fn send_changed(state: &SharedState) {
    if let Ok(s) = state.lock() {
        let _ = s.tx.send(crate::models::Msg::HostsChanged);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe_at(at: Instant, mtime: Option<SystemTime>) -> CachedProbe {
        CachedProbe {
            config_mtime: mtime,
            at,
            target: "u@h:22".into(),
            proxy: String::new(),
            info: None,
            failure: None,
        }
    }

    #[test]
    fn cache_is_fresh_within_ttl_and_same_mtime() {
        let now = SystemTime::now();
        assert!(probe_at(Instant::now(), Some(now)).fresh(Some(now)));
    }

    #[test]
    fn cache_expires_on_ttl_or_mtime_change() {
        let now = SystemTime::now();
        let old = Instant::now() - CACHE_TTL - Duration::from_secs(1);
        assert!(!probe_at(old, Some(now)).fresh(Some(now)));
        assert!(!probe_at(Instant::now(), Some(now)).fresh(Some(now + Duration::from_secs(1))));
        assert!(!probe_at(Instant::now(), None).fresh(Some(now)));
    }

    #[test]
    fn candidate_rows_show_resolved_target_in_all_done_states() {
        let (state, _rx) = crate::ui_state::AppState::new_test();
        let mut s = state.lock().expect("state lock");
        s.host_picker.entries.push(Candidate {
            key: "alias:web".into(),
            alias: "web".into(),
            destination: "web".into(),
            target: "deploy@10.0.0.11:22".into(),
            proxy: String::new(),
            status: CandidateStatus::Ready,
            info: Some(RemoteInfo {
                version: "27.3.1".into(),
                running: 2,
                total: 3,
            }),
            failure: None,
            host_id: None,
        });
        s.host_picker.entries.push(Candidate {
            key: "alias:db".into(),
            alias: "db".into(),
            destination: "db".into(),
            target: "root@10.0.0.12:2222".into(),
            proxy: String::new(),
            status: CandidateStatus::Failed,
            info: None,
            failure: Some(ProbeFailure {
                stage: crate::hosts::ProbeStage::Auth,
                summary: "Authentication failed",
                detail: "Permission denied".into(),
            }),
            host_id: None,
        });
        let rows = crate::ui_rows::build_host_candidates(&s);
        assert_eq!(rows.len(), 2);
        assert_eq!(
            rows[0].summary.to_string(),
            "deploy@10.0.0.11:22 · Docker v27.3.1 · 2/3 containers"
        );
        assert_eq!(
            rows[1].summary.to_string(),
            "root@10.0.0.12:2222 · Authentication failed"
        );
        assert_eq!(rows[1].detail.to_string(), "Permission denied");
    }
}
