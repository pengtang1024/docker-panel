//! UI 回调绑定
//!
//! 绑定入口与启动恢复在此；各区域回调按职责拆到子模块：
//! - `top_bar`：刷新 / 搜索 / 拉取 / 清理 / 主题切换
//! - `sub_bar`：视图 / 筛选 / 排序
//! - `dialogs`：拉取与清理弹窗
//! - `confirm_dialog`：统一删除确认弹窗

pub use super::callbacks_compose::bind as bind_compose_actions;
pub use super::callbacks_container::bind_container_actions;
use super::callbacks_drawer::bind_drawer;
pub use super::callbacks_image::bind_image_actions;
pub use super::callbacks_netvol::bind_netvol_actions;
use super::callbacks_sort::bind as bind_sort_actions;
use super::callbacks_update::bind_update;

use slint::{ComponentHandle, SharedString};

use crate::slint_gen::{AppActions, MainWindow, SettingsState, UiState};
use crate::ui_state::SharedState;

mod confirm_dialog;
mod dialogs;
mod sub_bar;
mod top_bar;

use confirm_dialog::bind_confirm_dialog;
use dialogs::{bind_cleanup_dialog, bind_pull_dialog};
use sub_bar::bind_sub_bar;
use top_bar::bind_top_bar;

pub fn bind_callbacks(ui: &MainWindow, state: &SharedState) {
    restore_config(ui, state);
    let actions = ui.global::<AppActions>();
    bind_top_bar(ui, &actions, state);
    bind_sub_bar(ui, &actions, state);
    bind_pull_dialog(ui, &actions, state);
    bind_cleanup_dialog(ui, &actions, state);
    bind_confirm_dialog(ui, &actions, state);
    bind_drawer(ui, &actions, state);
    bind_container_actions(ui, state);
    super::callbacks_terminal::bind_container_shell(ui, &actions, state);
    bind_compose_actions(ui, &actions, state);
    bind_image_actions(ui, state);
    bind_netvol_actions(ui, state);
    bind_sort_actions(ui, &actions, state);
    bind_update(ui, &actions, state);
    super::callbacks_settings::bind_settings(ui, &actions, state);
    super::callbacks_hosts::bind(ui, &actions, state);
    super::callbacks_ssh::bind(ui, &actions);
    super::callbacks_terminal::bind(ui, &actions, state);
    super::callbacks_sftp::bind(ui, &actions, state);
    super::callbacks_tunnel::bind(ui, &actions, state);
}

/// 启动时把持久化的配置灌回 Slint 属性
fn restore_config(ui: &MainWindow, state: &SharedState) {
    let Ok(s) = state.lock() else {
        crate::lock::poison("callbacks::restore_config");
        return;
    };
    ui.set_theme_mode(s.theme as i32);
    ui.global::<SettingsState>()
        .set_language(SharedString::from(s.language.as_str()));
    ui.set_view(s.view as i32);
    ui.set_filter(SharedString::from(s.filter.as_str()));
    ui.set_sort_field(s.sort_field.to_ui_index() as i32);
    // 三个资源列表的排序（打包值：低 3 位=列下标，第 3 位=降序标记）
    ui.global::<UiState>()
        .set_sort_images(s.sort_images.to_ui());
    ui.global::<UiState>()
        .set_sort_networks(s.sort_networks.to_ui());
    ui.global::<UiState>()
        .set_sort_volumes(s.sort_volumes.to_ui());
    ui.set_sort_desc(s.sort_desc);
    ui.set_search_q(SharedString::from(s.container_query.as_str()));
    ui.set_log_follow(s.log_follow);

    // 窗口 show、事件循环跑起来后再引导一次键盘焦点：
    // init 阶段的 force-focus 在部分后端会被窗口显示流程清掉，
    // 而 Slint 没有持久焦点元素时不派发任何按键事件（全局快捷键失效）。
    // run() 之前排队的 invoke 会被 winit 丢弃，故延时到循环启动后投递。
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ui.set_boot_tick(1);
            }
        });
    });
}
