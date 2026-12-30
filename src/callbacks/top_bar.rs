//! 顶栏回调：刷新 / 搜索 / 拉取 / 清理入口 / 主题切换

use slint::{ComponentHandle, SharedString};

use crate::slint_gen::{AppActions, MainWindow};
use crate::ui_state::{SharedState, ROWS_CONTAINERS, ROWS_IMAGES};

pub(super) fn bind_top_bar(ui: &MainWindow, actions: &AppActions, state: &SharedState) {
    {
        let s = state.clone();
        actions.on_refresh(move || {
            if let Some(mut st) = crate::lock::acquire(&s, "callbacks") {
                st.refresh();
            }
        });
    }
    {
        let s = state.clone();
        let ui_q = ui.as_weak();
        actions.on_search(move |text: SharedString| {
            let Some(ui) = ui_q.upgrade() else { return };
            {
                let q = text.to_string();
                let Ok(mut st) = s.lock() else {
                    crate::lock::poison("callbacks");
                    return;
                };
                st.container_query = q.clone();
                st.image_query = q;
                // 搜索框同时过滤容器与镜像，网络 / 卷不受影响
                st.rows_dirty(ROWS_CONTAINERS | ROWS_IMAGES);
                // 搜索词高频变更，不在每次按键时同步落盘；退出时 main 统一 persist
            }
            // 网络/卷无定时刷新，必须立即重建，否则过滤看不到效果
            if let Some(st) = crate::lock::acquire(&s, "callbacks") {
                crate::ui_apply::refresh_lists_now(&ui, &st);
            }
        });
    }
    {
        let ui_p = ui.as_weak();
        actions.on_pull(move || {
            let Some(ui) = ui_p.upgrade() else { return };
            ui.set_pull_open(true);
            ui.set_pull_input(SharedString::from(""));
            ui.set_pull_busy(false);
        });
    }
    {
        let ui_c = ui.as_weak();
        let s = state.clone();
        actions.on_cleanup(move || {
            let Some(ui) = ui_c.upgrade() else { return };
            // 打开前按当前列表回填各类候选数量（弹窗 .cnt 展示）
            if let Some(st) = crate::lock::acquire(&s, "callbacks") {
                let (a, b, c, d, e, f) = st.cleanup_counts();
                ui.set_cleanup_cnt_stopped(SharedString::from(a.to_string().as_str()));
                ui.set_cleanup_cnt_dangling(SharedString::from(b.to_string().as_str()));
                ui.set_cleanup_cnt_unused_images(SharedString::from(c.to_string().as_str()));
                ui.set_cleanup_cnt_unused_net(SharedString::from(d.to_string().as_str()));
                ui.set_cleanup_cnt_unused_vol(SharedString::from(e.to_string().as_str()));
                ui.set_cleanup_cnt_keep_latest(SharedString::from(f.to_string().as_str()));
            }
            // 每次打开都是新的一次操作：清掉上次的结果 / busy / 校验提示
            ui.set_cleanup_result(SharedString::from(""));
            ui.set_cleanup_busy(false);
            ui.set_cleanup_hint(SharedString::from(""));
            ui.set_cleanup_open(true);
        });
    }
    {
        let ui_t = ui.as_weak();
        let s = state.clone();
        actions.on_toggle_theme(move || {
            let Some(ui) = ui_t.upgrade() else { return };
            let next = if ui.get_theme_mode() >= 2 {
                0
            } else {
                ui.get_theme_mode() + 1
            };
            ui.set_theme_mode(next);
            if let Some(mut st) = crate::lock::acquire(&s, "callbacks") {
                st.theme = next as i64;
                st.persist();
            }
        });
    }
}
