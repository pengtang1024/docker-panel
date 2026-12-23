//! 镜像操作回调

use slint::{ComponentHandle, SharedString};

use crate::i18n::{t, trf};
use crate::slint_gen::{AppActions, MainWindow, UiState};
use crate::ui_state::{SelKind, SharedState};

pub fn bind_image_actions(ui: &MainWindow, state: &SharedState) {
    let actions = ui.global::<AppActions>();
    // 镜像卡片点击 → 打开抽屉 + inspect
    {
        let ui_a = ui.as_weak();
        let s = state.clone();
        actions.on_image_select(move |row_id: SharedString| {
            let name = row_id.to_string();
            let Some(ui) = ui_a.upgrade() else { return };
            crate::ui_apply::open_drawer(&ui, 0, false);
            // 选中对象变了：旧日志文本与状态提示都不再属于当前对象
            crate::ui_apply::clear_log_panel(&ui);
            if let Some(mut st) = crate::lock::acquire(&s, "callbacks_image") {
                st.select(SelKind::Image, name.clone());
                st.request_image_detail(name);
            }
        });
    }

    // 镜像卡片「运行」→ 浮层提示（按原型：不真启动容器）
    {
        let ui_a = ui.as_weak();
        let s = state.clone();
        actions.on_image_run(move |row_id: SharedString| {
            let name = row_id.to_string();
            let Some(ui) = ui_a.upgrade() else { return };
            crate::ui_apply::toast(&ui, &s, &trf("Run {0}", &[&name]));
        });
    }

    // 镜像删除 → 开确认弹窗（按 name 删，force=true 让 Docker 清掉所有 tag + layer）
    {
        let ui_a = ui.as_weak();
        actions.on_image_remove(move |row_id: SharedString| {
            let Some(ui) = ui_a.upgrade() else { return };
            let name = row_id.to_string();
            ui.set_confirm_scope(0);
            ui.set_confirm_data(SharedString::from(&name));
            ui.set_confirm_title(SharedString::from(t("Remove image")));
            ui.set_confirm_body(SharedString::from(t(
                "This will remove all tags and layers.",
            )));
            ui.set_confirm_detail(SharedString::from(&name));
            ui.set_confirm_primary(SharedString::from(t("Remove")));
            ui.set_confirm_open(true);
        });
    }

    // 镜像 checkbox 切换选中
    {
        let ui_c = ui.as_weak();
        let s = state.clone();
        actions.on_image_toggle_select(move |row_id: SharedString| {
            let Some(ui) = ui_c.upgrade() else { return };
            if let Some(mut st) = crate::lock::acquire(&s, "callbacks_image") {
                st.batch.toggle(row_id.to_string());
                let n = st.batch.selected_ids.len() as i32;
                drop(st);
                ui.global::<UiState>().set_batch_count(n);
            }
        });
    }
}
