//! 主机栏行构建（从 AppState 的主机注册表生成 Slint 行）。

use crate::host_switch::CandidateStatus;
use crate::hosts::HostStatus;
use crate::i18n::{t, trf};
use crate::slint_gen::{HostCandidateRow, HostRow};
use crate::ui_state::AppState;

pub fn build_host_rows(s: &AppState) -> Vec<HostRow> {
    let active = s.hosts.active_id();
    let mut rows: Vec<HostRow> = s
        .hosts
        .iter()
        .map(|rt| HostRow {
            id: rt.config.id.clone().into(),
            label: if rt.config.kind == crate::hosts::HostKind::Local {
                crate::i18n::t("Local")
            } else {
                rt.config.label.clone()
            }
            .into(),
            kind: if rt.config.kind == crate::hosts::HostKind::Local {
                0
            } else {
                1
            },
            status: rt.status.code(),
            version: rt.version.clone().into(),
            target: rt
                .config
                .ssh
                .as_ref()
                .map(|ssh| ssh.destination.clone())
                .unwrap_or_default()
                .into(),
            running: rt.running,
            total: rt.total,
            err: rt.last_error.clone().into(),
            active: rt.config.id == active,
        })
        .collect();
    rows.sort_by(|a, b| {
        let al = a.kind == 0;
        let bl = b.kind == 0;
        bl.cmp(&al)
            .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
    });
    // 兜底：状态码越界时按断线处理，避免 UI 侧颜色表达式拿到未知值
    for row in &mut rows {
        if !(0..=4).contains(&row.status) {
            row.status = HostStatus::Error.code();
        }
    }
    rows
}

/// 添加主机弹窗的候选行（状态 → 文案在 UI 边缘完成，AppState 只存原始数据）。
pub fn build_host_candidates(s: &AppState) -> Vec<HostCandidateRow> {
    s.host_picker
        .entries
        .iter()
        .map(|c| {
            let (summary, detail) = match c.status {
                CandidateStatus::Ready => (
                    with_target_prefix(
                        &c.target,
                        c.info.as_ref().map(info_text).unwrap_or_default(),
                    ),
                    String::new(),
                ),
                CandidateStatus::Failed => (
                    with_target_prefix(
                        &c.target,
                        c.failure.as_ref().map(|f| t(f.summary)).unwrap_or_default(),
                    ),
                    c.failure
                        .as_ref()
                        .map(|f| f.detail.clone())
                        .unwrap_or_default(),
                ),
                CandidateStatus::NeedsAuth => (
                    with_target_prefix(
                        &c.target,
                        c.failure.as_ref().map(|f| t(f.summary)).unwrap_or_default(),
                    ),
                    c.failure
                        .as_ref()
                        .map(|f| f.detail.clone())
                        .unwrap_or_default(),
                ),
                CandidateStatus::Added => (
                    with_target_prefix(&c.target, t("Already added")),
                    String::new(),
                ),
                _ => (String::new(), String::new()),
            };
            HostCandidateRow {
                key: c.key.clone().into(),
                alias: c.alias.clone().into(),
                destination: c.destination.clone().into(),
                target: c.target.clone().into(),
                proxy: c.proxy.clone().into(),
                status: c.status.code(),
                summary: summary.into(),
                detail: detail.into(),
            }
        })
        .collect()
}

/// 候选行的次行摘要带上解析后的目标（`user@IP:port`），避免几个别名指向同一台机器时看不清。
fn with_target_prefix(target: &str, text: String) -> String {
    let target = target.trim();
    if target.is_empty() {
        text
    } else if text.is_empty() {
        target.to_string()
    } else {
        format!("{target} · {text}")
    }
}

fn info_text(info: &crate::hosts::RemoteInfo) -> String {
    let running = info.running.to_string();
    let total = info.total.to_string();
    trf(
        "Docker v{0} · {1}/{2} containers",
        &[&info.version, &running, &total],
    )
}
