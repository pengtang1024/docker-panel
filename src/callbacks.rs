//! UI 回调绑定

pub use super::callbacks_compose::bind as bind_compose_actions;
pub use super::callbacks_container::bind_container_actions;
use super::callbacks_drawer::bind_drawer;
pub use super::callbacks_image::bind_image_actions;
pub use super::callbacks_netvol::bind_netvol_actions;
use super::callbacks_sort::bind as bind_sort_actions;
use super::callbacks_update::bind_update;

use slint::{ComponentHandle, SharedString};

use crate::docker;
use crate::i18n::trf;
use crate::models::{Msg, SortField};
use crate::slint_gen::*;
use crate::ui_state::{SharedState, ROWS_CONTAINERS, ROWS_IMAGES};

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

fn bind_top_bar(ui: &MainWindow, actions: &AppActions, state: &SharedState) {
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

fn bind_sub_bar(ui: &MainWindow, actions: &AppActions, state: &SharedState) {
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

fn bind_pull_dialog(_ui: &MainWindow, actions: &AppActions, state: &SharedState) {
    {
        let ui_p = _ui.as_weak();
        actions.on_pull_close(move || {
            let Some(ui) = ui_p.upgrade() else { return };
            ui.set_pull_open(false);
        });
    }
    {
        let ui_p = _ui.as_weak();
        let s = state.clone();
        actions.on_pull_submit(move |spec: SharedString| {
            let Some(ui) = ui_p.upgrade() else { return };
            let text = spec.to_string();
            if text.trim().is_empty() {
                // 校验失败留在弹窗状态行里（弹窗保持打开），不写底栏
                ui.set_pull_status(SharedString::from(crate::i18n::t(
                    "Please enter an image name",
                )));
                return;
            }
            ui.set_pull_busy(true);
            let (rt_handle, tx) = {
                let Ok(st) = s.lock() else {
                    crate::lock::poison("callbacks");
                    return;
                };
                (st.rt.handle().clone(), st.tx.clone())
            };
            rt_handle.spawn(async move {
                let tx_clone = tx.clone();
                let result = docker::pull_image(&text, move |progress| {
                    let _ = tx_clone.send(Msg::PullProgress(progress));
                })
                .await;
                let _ = tx.send(Msg::PullDone(result));
            });
        });
    }
}

fn bind_cleanup_dialog(_ui: &MainWindow, actions: &AppActions, state: &SharedState) {
    {
        let ui_c = _ui.as_weak();
        actions.on_cleanup_close(move || {
            let Some(ui) = ui_c.upgrade() else { return };
            ui.set_cleanup_open(false);
        });
    }
    {
        let ui_c = _ui.as_weak();
        let s = state.clone();
        actions.on_cleanup_submit(
            move |stopped: bool,
                  dangling: bool,
                  unused_net: bool,
                  unused_vol: bool,
                  unused_images: bool,
                  keep_latest: bool| {
                let Some(ui) = ui_c.upgrade() else { return };
                if !stopped
                    && !dangling
                    && !unused_net
                    && !unused_vol
                    && !unused_images
                    && !keep_latest
                {
                    ui.set_cleanup_hint(SharedString::from(crate::i18n::t(
                        "Select at least one item",
                    )));
                    return;
                }
                ui.set_cleanup_busy(true);
                ui.set_cleanup_hint(SharedString::from(""));
                ui.set_cleanup_result(SharedString::from(""));
                let (rt_handle, tx) = {
                    let Ok(st) = s.lock() else {
                        crate::lock::poison("callbacks");
                        return;
                    };
                    (st.rt.handle().clone(), st.tx.clone())
                };
                rt_handle.spawn(async move {
                    let result = docker::cleanup(
                        stopped,
                        dangling,
                        unused_net,
                        unused_vol,
                        unused_images,
                        keep_latest,
                    )
                    .await;
                    let _ = tx.send(Msg::CleanupDone(result));
                });
            },
        );
    }
}

/// 统一删除/危险操作确认弹窗的确认/取消绑定。
/// 所有删除入口都只负责「写 confirm_* 根属性 + confirm_open=true」，
/// 实际删除统一在这里根据 confirm_scope + confirm_data + view 分发执行。
fn bind_confirm_dialog(ui: &MainWindow, actions: &AppActions, state: &SharedState) {
    let ui_c = ui.as_weak();
    let state_c = state.clone();

    // 取消：关弹窗 + 清空根属性；**不**清 batch（用户可能还想继续选）
    {
        let ui_h = ui_c.clone();
        actions.on_confirm_cancel(move || {
            let Some(ui) = ui_h.upgrade() else { return };
            ui.set_confirm_open(false);
            ui.set_confirm_title(SharedString::from(""));
            ui.set_confirm_body(SharedString::from(""));
            ui.set_confirm_detail(SharedString::from(""));
            ui.set_confirm_primary(SharedString::from(""));
            ui.set_confirm_cancel_label(SharedString::from(""));
        });
    }

    // 确认：读 confirm_scope + confirm_data + view 分发实际删除
    {
        let ui_h = ui_c.clone();
        let s = state_c.clone();
        actions.on_confirm_confirm(move || {
            let Some(ui) = ui_h.upgrade() else { return };
            let scope = ui.get_confirm_scope();
            let data = ui.get_confirm_data().to_string();
            let (view, rt_handle, tx) = match s.lock() {
                Ok(st) => (st.view as i32, st.rt.handle().clone(), st.tx.clone()),
                Err(_) => {
                    crate::lock::poison("confirm_dialog");
                    return;
                }
            };

            // 先关弹窗 + 清空（避免长操作阻塞 UI）
            ui.set_confirm_open(false);
            ui.set_confirm_title(SharedString::from(""));
            ui.set_confirm_body(SharedString::from(""));
            ui.set_confirm_detail(SharedString::from(""));
            ui.set_confirm_primary(SharedString::from(""));
            ui.set_confirm_cancel_label(SharedString::from(""));

            match scope {
                // scope=0 单删：data 是 id/name；view 决定删什么类型
                0 => {
                    let id = data.clone();
                    let tx = tx.clone();
                    let rt = rt_handle.clone();
                    rt.spawn(async move {
                        let (desc, result) = match view {
                            1 => (
                                trf("Remove image {0}", &[&id]),
                                docker::remove_image(&id, "").await,
                            ),
                            2 => (
                                trf("Remove network {0}", &[&id]),
                                docker::remove_network(&id).await,
                            ),
                            3 => (
                                trf("Remove volume {0}", &[&id]),
                                docker::remove_volume(&id).await,
                            ),
                            _ => (
                                trf("Remove container {0}", &[&id]),
                                docker::remove_container(&id).await,
                            ),
                        };
                        let _ = tx.send(Msg::ActionDone(desc, result));
                    });
                }
                // scope=1 批量删：data 是逗号分隔 ids；view 决定类型；删完清 batch
                1 => {
                    let ids: Vec<String> = data
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    let ids = ids.clone();
                    for id in ids {
                        let tx = tx.clone();
                        let rt = rt_handle.clone();
                        rt.spawn(async move {
                            let (desc, result) = match view {
                                1 => (
                                    trf("Remove image {0}", &[&id]),
                                    docker::remove_image(&id, "").await,
                                ),
                                2 => (
                                    trf("Remove network {0}", &[&id]),
                                    docker::remove_network(&id).await,
                                ),
                                3 => (
                                    trf("Remove volume {0}", &[&id]),
                                    docker::remove_volume(&id).await,
                                ),
                                _ => (
                                    trf("Remove container {0}", &[&id]),
                                    docker::remove_container(&id).await,
                                ),
                            };
                            let _ = tx.send(Msg::ActionDone(desc, result));
                        });
                    }
                    // 执行完批量删后清 batch 状态
                    if let Some(mut st) = crate::lock::acquire(&s, "confirm_batch_cleanup") {
                        st.batch.clear();
                        drop(st);
                        if let Some(ui) = ui_h.upgrade() {
                            ui.global::<crate::slint_gen::UiState>().set_batch_count(0);
                            ui.global::<crate::slint_gen::UiState>().set_sel_mode(false);
                        }
                    }
                }
                // scope=3 镜像多 tag 清理：data = 逗号分隔 tag 列表；镜像名从 drawer_tag_cleanup_name 根属性读
                3 => {
                    let name = ui.get_drawer_tag_cleanup_name().to_string();
                    if name.is_empty() {
                        return;
                    }
                    let tags: Vec<String> = data
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    for tag in tags {
                        let tx = tx.clone();
                        let rt = rt_handle.clone();
                        let image_name = name.clone();
                        rt.spawn(async move {
                            let desc = trf("Remove tag {0}:{1}", &[&image_name, &tag]);
                            let result = docker::remove_image_tag(&image_name, &tag).await;
                            let _ = tx.send(Msg::ActionDone(desc, result));
                        });
                    }
                    // 清理完关抽屉（镜像列表会在下次刷新时重建）
                    if let Some(ui) = ui_h.upgrade() {
                        ui.set_drawer_open(false);
                    }
                }
                // scope=2 compose 分组删：data = group key（project:xxx / svc:xxx/yyy）
                2 => {
                    let key = data.clone();
                    let Ok(st) = s.lock() else {
                        crate::lock::poison("confirm_scope_2");
                        return;
                    };
                    let members = crate::ui_rows::group_members(&st, &key);
                    let member_ids: Vec<String> = members.iter().map(|m| m.id.clone()).collect();
                    drop(st);
                    for id in member_ids {
                        crate::callbacks_container::spawn_container_op(
                            &s,
                            &id,
                            crate::callbacks_container::OpKind::Remove,
                        );
                    }
                }
                // scope=4 移除主机：data = 主机 id
                4 => {
                    crate::host_switch::delete_host(s.clone(), data.clone());
                }
                _ => {}
            }
        });
    }
}
