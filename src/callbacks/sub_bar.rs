//! 筛选栏回调：视图切换 / 筛选 / 排序

use slint::{ComponentHandle, SharedString};

use crate::models::SortField;
use crate::slint_gen::{AppActions, MainWindow};
use crate::ui_state::{SharedState, ROWS_CONTAINERS};

pub(super) fn bind_sub_bar(ui: &MainWindow, actions: &AppActions, state: &SharedState) {
    {
        let s = state.clone();
        let ui_f = ui.as_weak();
        actions.on_set_view(move |v: i32| {
            // 必须同步更新 UI 属性，否则画面冻结在启动恢复值（点击/快捷键切视图均失效）
            if let Some(ui) = ui_f.upgrade() {
                ui.set_view(v);
            }
            if let Some(mut st) = crate::lock::acquire(&s, "callbacks") {
                // 视图切换时清空多选状态：不同视图的资源 id 互不兼容
                st.batch.clear();
                st.view = v as i64;
                st.persist();
                drop(st);
                if let Some(ui) = ui_f.upgrade() {
                    ui.global::<crate::slint_gen::UiState>().set_batch_count(0);
                    ui.global::<crate::slint_gen::UiState>().set_sel_mode(false);
                }
            }
            if v == 4 {
                let host = crate::lock::acquire(&s, "callbacks").and_then(|st| {
                    st.hosts
                        .get(st.hosts.active_id())
                        .map(|host| host.config.clone())
                });
                if let Some(host) = host {
                    crate::ssh::terminal::open(host);
                }
                if let Some(ui) = ui_f.upgrade() {
                    let ts = ui.global::<crate::slint_gen::TerminalState>();
                    ts.set_focus_request(ts.get_focus_request() + 1);
                }
            }
            if v == 5 {
                let host = crate::lock::acquire(&s, "callbacks").and_then(|st| {
                    st.hosts
                        .get(st.hosts.active_id())
                        .map(|host| host.config.clone())
                });
                if let Some(host) = host {
                    crate::ssh::sftp::open(host);
                }
            }
            if v == 6 {
                let host = crate::lock::acquire(&s, "callbacks").and_then(|st| {
                    st.hosts
                        .get(st.hosts.active_id())
                        .map(|host| host.config.clone())
                });
                if let Some(host) = host {
                    crate::ssh::tunnel::open(host);
                }
            }
        });
    }
    {
        let s = state.clone();
        let ui_f = ui.as_weak();
        actions.on_set_filter(move |f: SharedString| {
            let Some(ui) = ui_f.upgrade() else { return };
            ui.set_filter(f.clone());
            {
                let key = f.to_string();
                let Ok(mut st) = s.lock() else {
                    crate::lock::poison("callbacks");
                    return;
                };
                st.filter = key;
                st.rows_dirty(ROWS_CONTAINERS);
                st.persist();
            }
            if let Some(st) = crate::lock::acquire(&s, "callbacks") {
                crate::ui_apply::refresh_lists_now(&ui, &st);
            }
        });
    }
    {
        // Slint 索引：0=Name 1=Cpu 2=Mem 3=Disk 4=Status
        let s = state.clone();
        let ui_f = ui.as_weak();
        actions.on_set_sort(move |f: i32| {
            let Some(ui) = ui_f.upgrade() else { return };
            let (field_idx, desc) = {
                let new_field = SortField::from_ui_index(f as i64);
                let Ok(mut st) = s.lock() else {
                    crate::lock::poison("callbacks");
                    return;
                };
                // 切换到新字段默认降序；同字段重复点击则翻转方向
                st.sort_desc = st.sort_field != new_field || !st.sort_desc;
                st.sort_field = new_field;
                st.rows_dirty(ROWS_CONTAINERS);
                st.persist();
                (st.sort_field.to_ui_index() as i32, st.sort_desc)
            };
            // 排序状态由回调独占写入（与 filter/view 一致）：consumer 心跳拿到的是
            // 旧快照，回写会把箭头打回旧方向 —— 排序状态与上下箭头偶发不一致的根因
            ui.set_sort_field(field_idx);
            ui.set_sort_desc(desc);
            if let Some(st) = crate::lock::acquire(&s, "callbacks") {
                crate::ui_apply::refresh_lists_now(&ui, &st);
            }
        });
    }
    {
        let s = state.clone();
        let ui_f = ui.as_weak();
        actions.on_set_sort_dir(move || {
            let Some(ui) = ui_f.upgrade() else { return };
            let desc = {
                let Ok(mut st) = s.lock() else {
                    crate::lock::poison("callbacks");
                    return;
                };
                st.sort_desc = !st.sort_desc;
                st.rows_dirty(ROWS_CONTAINERS);
                st.persist();
                st.sort_desc
            };
            // 同上：方向箭头只由回调写，consumer 不再回写快照值
            ui.set_sort_desc(desc);
            if let Some(st) = crate::lock::acquire(&s, "callbacks") {
                crate::ui_apply::refresh_lists_now(&ui, &st);
            }
        });
    }
}
