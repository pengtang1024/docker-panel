//! Drawer 回调绑定（Tab 切换 + 日志工具条：跟随/复制/清空）

use std::sync::atomic::Ordering;

use slint::{ComponentHandle, SharedString};

use crate::slint_gen::*;
use crate::ui_state::{SelKind, SharedState};

pub fn bind_drawer(ui: &MainWindow, actions: &AppActions, state: &SharedState) {
    {
        let ui_d = ui.as_weak();
        actions.on_drawer_close(move || {
            let Some(ui) = ui_d.upgrade() else { return };
            ui.set_drawer_open(false);
        });
    }
    {
        let ui_d = ui.as_weak();
        let s = state.clone();
        actions.on_drawer_tab(move |t: i32| {
            let Some(ui) = ui_d.upgrade() else { return };
            ui.set_drawer_tab(t);
            // 切到「日志」Tab 时，若当前选中是容器则即时建立日志跟随流
            // （卡片 ⋯→日志 已走 container_logs；此处覆盖用户手动点 Tab 的路径）
            if t == 1 {
                let new_stream = {
                    let Ok(mut st) = s.lock() else {
                        crate::lock::poison("callbacks_drawer");
                        return;
                    };
                    if st.sel.kind == SelKind::Container && !st.sel.is_empty() {
                        let id = st.sel.key.clone();
                        st.ensure_follow(&id)
                    } else {
                        false
                    }
                };
                // 新建的流没有「正在重连」之类的历史状态，清掉残留提示（保留日志文本）
                if new_stream {
                    crate::ui_apply::clear_log_status(&ui);
                }
            }
        });
    }
    {
        let ui_d = ui.as_weak();
        let s = state.clone();
        actions.on_log_toggle_follow(move || {
            let Some(ui) = ui_d.upgrade() else { return };
            let next = !ui.get_log_follow();
            ui.set_log_follow(next);
            if let Some(mut st) = crate::lock::acquire(&s, "callbacks_drawer") {
                st.log_follow = next;
                st.persist();
            }
        });
    }
    {
        let ui_d = ui.as_weak();
        let s = state.clone();
        actions.on_log_copy(move || {
            let Some(ui) = ui_d.upgrade() else { return };
            let (text, filtered) = match crate::lock::acquire(&s, "callbacks_drawer::log_copy") {
                Some(st) => {
                    let q = st.log.filter.trim().to_lowercase();
                    let text = if q.is_empty() {
                        st.log.logs.join("\n")
                    } else {
                        st.log
                            .logs
                            .iter()
                            .filter(|line| line.to_lowercase().contains(&q))
                            .cloned()
                            .collect::<Vec<_>>()
                            .join("\n")
                    };
                    (text, !q.is_empty())
                }
                None => return,
            };
            if text.is_empty() {
                let msg = if filtered {
                    crate::i18n::t("No matching logs")
                } else {
                    crate::i18n::t("Log is empty")
                };
                crate::ui_apply::toast(&ui, &s, &msg);
                return;
            }
            let n = text.lines().count();
            let msg = match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(text)) {
                Ok(()) => crate::i18n::trf("Copied {0} log lines", &[&n.to_string()]),
                Err(_) => crate::i18n::t("Copy failed"),
            };
            crate::ui_apply::toast(&ui, &s, &msg);
        });
    }
    {
        let ui_d = ui.as_weak();
        let s = state.clone();
        actions.on_log_clear(move || {
            let Some(ui) = ui_d.upgrade() else { return };
            if let Some(mut st) = crate::lock::acquire(&s, "callbacks_drawer") {
                st.clear_log_buffer();
            }
            crate::ui_apply::clear_log_panel(&ui);
            crate::ui_apply::toast(&ui, &s, &crate::i18n::t("Log cleared"));
        });
    }
    // 日志关键字过滤：只重建显示模型（Reset），bump log_epoch 丢弃迟到的旧批次。
    {
        let ui_d = ui.as_weak();
        let s = state.clone();
        actions.on_log_filter(move |q: SharedString| {
            let Some(ui) = ui_d.upgrade() else { return };
            let query = q.to_string();
            let (rows, matches, total) = {
                let Some(mut st) = crate::lock::acquire(&s, "callbacks_drawer::log_filter") else {
                    return;
                };
                st.log.filter = query;
                st.log.log_epoch.fetch_add(1, Ordering::AcqRel);
                let rows = crate::render::filtered_log_rows(&st.log.logs, &st.log.filter);
                let matches = rows.len() as i32;
                let total = st.log.logs.len() as i32;
                st.commit_log_sync();
                (rows, matches, total)
            };
            ui.set_log_rows(crate::render::logs_sync(
                crate::render::LogModelSync::Reset(rows),
            ));
            ui.set_log_matches(matches);
            ui.set_log_total(total);
        });
    }

    {
        let ui_d = ui.as_weak();
        let s = state.clone();
        actions.on_value_copy(move |v: SharedString| {
            let Some(ui) = ui_d.upgrade() else { return };
            let text = v.as_str().to_string();
            let n = text.chars().count();
            let msg = match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(text)) {
                Ok(()) => crate::i18n::trf("Copied {0} chars", &[&n.to_string()]),
                Err(_) => crate::i18n::t("Copy failed"),
            };
            crate::ui_apply::toast(&ui, &s, &msg);
        });
    }

    // 镜像多 tag 清理 → 开确认弹窗（scope=3 由 bind_confirm_dialog 里的 tag 清理分支处理）
    {
        let ui_d = ui.as_weak();
        actions.on_drawer_tag_cleanup(move || {
            let Some(ui) = ui_d.upgrade() else { return };
            let name = ui.get_drawer_tag_cleanup_name().to_string();
            let remove = ui.get_drawer_tag_cleanup_remove().to_string();
            if name.is_empty() || remove.is_empty() { return; }
            let tags_count = remove.split(',').filter(|t| !t.is_empty()).count();
            ui.set_confirm_scope(3);
            ui.set_confirm_data(SharedString::from(&remove));
            ui.set_confirm_title(SharedString::from(crate::i18n::t("Remove old tags")));
            ui.set_confirm_body(SharedString::from(&crate::i18n::trf(
                "Removes {0} tag(s) from {1}. The image layers and the latest/highest version tag will be kept.",
                &[&tags_count.to_string(), &name],
            )));
            ui.set_confirm_detail(SharedString::from(&remove));
            ui.set_confirm_primary(SharedString::from(crate::i18n::t("Remove tags")));
            ui.set_confirm_open(true);
        });
    }
}
