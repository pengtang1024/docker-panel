//! 网络 / 卷操作回调（AppActions global）
//!
//! 网络与卷没有定时刷新，选中后必须**立即**重建抽屉内容（不等下一次 Msg），
//! 否则抽屉会停留在上一次选中的资源上。

use slint::{ComponentHandle, SharedString};

use crate::i18n::t;
use crate::slint_gen::{AppActions, MainWindow, UiState};
use crate::ui_state::{SelKind, SharedState};

pub fn bind_netvol_actions(ui: &MainWindow, state: &SharedState) {
    let actions = ui.global::<AppActions>();

    // 网络卡片点击 → 打开抽屉
    {
        let ui_a = ui.as_weak();
        let s = state.clone();
        actions.on_network_select(move |row_id: SharedString| {
            let id = row_id.to_string();
            let Some(ui) = ui_a.upgrade() else { return };
            open_selected(&ui, &s, SelKind::Network, id);
        });
    }

    // 卷卡片点击 → 打开抽屉
    {
        let ui_a = ui.as_weak();
        let s = state.clone();
        actions.on_volume_select(move |row_name: SharedString| {
            let name = row_name.to_string();
            let Some(ui) = ui_a.upgrade() else { return };
            open_selected(&ui, &s, SelKind::Volume, name);
        });
    }

    // 删除网络 → 开确认弹窗
    {
        let ui_a = ui.as_weak();
        actions.on_network_remove(move |row_id: SharedString| {
            let Some(ui) = ui_a.upgrade() else { return };
            let id = row_id.to_string();
            ui.set_confirm_scope(0);
            ui.set_confirm_data(SharedString::from(&id));
            ui.set_confirm_title(SharedString::from(t("Remove network")));
            ui.set_confirm_body(SharedString::from(t("This action cannot be undone.")));
            ui.set_confirm_detail(SharedString::from(&id));
            ui.set_confirm_primary(SharedString::from(t("Remove")));
            ui.set_confirm_open(true);
        });
    }

    // 删除卷 → 开确认弹窗
    {
        let ui_a = ui.as_weak();
        actions.on_volume_remove(move |row_name: SharedString| {
            let Some(ui) = ui_a.upgrade() else { return };
            let name = row_name.to_string();
            ui.set_confirm_scope(0);
            ui.set_confirm_data(SharedString::from(&name));
            ui.set_confirm_title(SharedString::from(t("Remove volume")));
            ui.set_confirm_body(SharedString::from(t("This action cannot be undone.")));
            ui.set_confirm_detail(SharedString::from(&name));
            ui.set_confirm_primary(SharedString::from(t("Remove")));
            ui.set_confirm_open(true);
        });
    }

    // 网络 checkbox 切换选中
    {
        let ui_c = ui.as_weak();
        let s = state.clone();
        actions.on_network_toggle_select(move |row_id: SharedString| {
            let Some(ui) = ui_c.upgrade() else { return };
            if let Some(mut st) = crate::lock::acquire(&s, "callbacks_netvol") {
                st.batch.toggle(row_id.to_string());
                let n = st.batch.selected_ids.len() as i32;
                drop(st);
                ui.global::<UiState>().set_batch_count(n);
            }
        });
    }

    // 卷 checkbox 切换选中
    {
        let ui_c = ui.as_weak();
        let s = state.clone();
        actions.on_volume_toggle_select(move |row_name: SharedString| {
            let Some(ui) = ui_c.upgrade() else { return };
            if let Some(mut st) = crate::lock::acquire(&s, "callbacks_netvol") {
                st.batch.toggle(row_name.to_string());
                let n = st.batch.selected_ids.len() as i32;
                drop(st);
                ui.global::<UiState>().set_batch_count(n);
            }
        });
    }
}

/// 写选中项 → 立即按当前 AppState 重建抽屉内容并灌入 UI
fn open_selected(ui: &MainWindow, s: &SharedState, kind: SelKind, key: String) {
    // 选中对象变了：旧日志文本与状态提示都不再属于当前对象
    crate::ui_apply::clear_log_panel(ui);
    let data = {
        let Ok(mut st) = s.lock() else {
            crate::lock::poison("callbacks_netvol");
            return;
        };
        st.select(kind, key);
        crate::detail_fmt::build_drawer_data(&st)
    };
    // 从分组合并日志切到网络/卷详情：恢复详情/环境 Tab
    crate::ui_apply::open_drawer(ui, 0, false);
    if let Some(d) = data {
        crate::ui_apply::apply_drawer(ui, &d);
    }
}
