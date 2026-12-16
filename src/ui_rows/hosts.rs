//! 主机栏行构建（从 AppState 的主机注册表生成 Slint 行）。

use crate::hosts::HostStatus;
use crate::slint_gen::HostRow;
use crate::ui_state::AppState;

pub fn build_host_rows(s: &AppState) -> Vec<HostRow> {
    let active = s.hosts.active_id();
    let mut rows: Vec<HostRow> = s
        .hosts
        .iter()
        .map(|rt| HostRow {
            id: rt.config.id.clone().into(),
            label: rt.config.label.clone().into(),
            kind: if rt.config.kind == crate::hosts::HostKind::Local {
                0
            } else {
                1
            },
            status: rt.status.code(),
            version: if rt.version.is_empty() {
                crate::detail_fmt::dash().into()
            } else {
                rt.version.clone().into()
            },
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
