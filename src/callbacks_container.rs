//! 容器操作回调（AppActions global）

use slint::{ComponentHandle, SharedString};

use crate::docker;
use crate::i18n::trf;
use crate::models::Msg;
use crate::slint_gen::*;
use crate::ui_state::{SelKind, SharedState};

pub fn bind_container_actions(ui: &MainWindow, state: &SharedState) {
    let actions = ui.global::<AppActions>();
    // 容器启停切换
    {
        let ui_a = ui.as_weak();
        let s = state.clone();
        actions.on_container_toggle(move |row_id: SharedString| {
            let id = row_id.to_string();
            if ui_a.upgrade().is_none() {
                return;
            }
            // 不再写「正在切换容器…」：底栏只显示稳定连接状态，
            // 且启停结果本来就由 /events 刷新的行状态可见（规范 #16）。

            let is_running = {
                let Ok(st) = s.lock() else {
                    crate::lock::poison("callbacks_container");
                    return;
                };
                st.containers
                    .iter()
                    .find(|c| c.id == id)
                    .map(|c| c.is_running())
                    .unwrap_or(false)
            };
            let (rt_handle, tx) = {
                let Ok(st) = s.lock() else {
                    crate::lock::poison("callbacks_container");
                    return;
                };
                (st.rt.handle().clone(), st.tx.clone())
            };
            if is_running {
                rt_handle.spawn(async move {
                    match docker::stop_container(&id).await {
                        Ok(_) => {
                            let _ = tx
                                .send(Msg::ActionDone("Container stopped".into(), Ok("ok".into())));
                        }
                        Err(e) => {
                            let _ = tx.send(Msg::ActionDone("Failed to stop".into(), Err(e)));
                        }
                    }
                });
            } else {
                rt_handle.spawn(async move {
                    match docker::start_container(&id).await {
                        Ok(_) => {
                            let _ = tx
                                .send(Msg::ActionDone("Container started".into(), Ok("ok".into())));
                        }
                        Err(e) => {
                            let _ = tx.send(Msg::ActionDone("Failed to start".into(), Err(e)));
                        }
                    }
                });
            }
        });
    }

    // 容器重启
    {
        let s = state.clone();
        actions.on_container_restart(move |row_id: SharedString| {
            let id = row_id.to_string();
            let (rt_handle, tx) = {
                let Ok(st) = s.lock() else {
                    crate::lock::poison("callbacks_container");
                    return;
                };
                (st.rt.handle().clone(), st.tx.clone())
            };
            rt_handle.spawn(async move {
                match docker::restart_container(&id).await {
                    Ok(_) => {
                        let _ = tx.send(Msg::ActionDone(
                            "Container restarted".into(),
                            Ok("ok".into()),
                        ));
                    }
                    Err(e) => {
                        let _ = tx.send(Msg::ActionDone("Failed to restart".into(), Err(e)));
                    }
                }
            });
        });
    }

    // 容器删除 → 开确认弹窗
    {
        let ui_a = ui.as_weak();
        actions.on_container_remove(move |row_id: SharedString| {
            let Some(ui) = ui_a.upgrade() else { return };
            let id = row_id.to_string();
            ui.set_confirm_scope(0);
            ui.set_confirm_data(SharedString::from(&id));
            ui.set_confirm_title(SharedString::from("Remove container"));
            ui.set_confirm_body(SharedString::from("This action cannot be undone."));
            ui.set_confirm_detail(SharedString::from(&id));
            ui.set_confirm_primary(SharedString::from("Remove"));
            ui.set_confirm_open(true);
        });
    }

    // 容器 inspect（锁内）：写选中项，详情 Msg 到达后抽屉按容器渲染。
    // 同时清空 UI 上的旧日志文本与状态提示：clear_logs 不发 Msg，若只清 state，
    // 新容器还没产生日志时日志页会一直显示上一个容器的内容。
    let bind_inspect = |ui: &MainWindow, s: &SharedState, id: String| {
        crate::ui_apply::clear_log_panel(ui);
        if let Some(mut st) = crate::lock::acquire(s, "callbacks_container") {
            st.select(SelKind::Container, id.clone());
            st.request_detail(id);
        }
    };

    // 卡片点击 → 打开抽屉 + inspect
    {
        let ui_a = ui.as_weak();
        let s = state.clone();
        actions.on_container_select(move |row_id: SharedString| {
            let id = row_id.to_string();
            let Some(ui) = ui_a.upgrade() else { return };
            crate::ui_apply::open_drawer(&ui, 0, false);
            bind_inspect(&ui, &s, id);
        });
    }

    // 日志按钮 → 打开抽屉日志 tab + follow_logs
    {
        let ui_a = ui.as_weak();
        let s = state.clone();
        actions.on_container_logs(move |row_id: SharedString| {
            let id = row_id.to_string();
            let Some(ui) = ui_a.upgrade() else { return };
            crate::ui_apply::open_drawer(&ui, 1, false);
            bind_inspect(&ui, &s, id.clone());
            let new_stream = match crate::lock::acquire(&s, "callbacks_container") {
                Some(mut st) => st.ensure_follow(&id),
                None => false,
            };
            // 新建的流没有「正在重连」之类的历史状态，清掉残留提示
            if new_stream {
                crate::ui_apply::clear_log_status(&ui);
            }
        });
    }

    // Checkbox 切换选中
    {
        let ui_c = ui.as_weak();
        let s = state.clone();
        actions.on_container_toggle_select(move |row_id: SharedString| {
            let Some(ui) = ui_c.upgrade() else { return };
            if let Some(mut st) = crate::lock::acquire(&s, "callbacks_container") {
                st.batch.toggle(row_id.to_string());
                let n = st.batch.selected_ids.len() as i32;
                drop(st);
                ui.global::<UiState>().set_batch_count(n);
            }
        });
    }

    // 批量清除
    {
        let ui_b = ui.as_weak();
        let s = state.clone();
        actions.on_batch_clear(move || {
            if let Some(mut st) = crate::lock::acquire(&s, "callbacks_container") {
                st.batch.clear();
                drop(st);
                if let Some(ui) = ui_b.upgrade() {
                    ui.global::<UiState>().set_batch_count(0);
                    ui.global::<UiState>().set_sel_mode(false);
                }
            }
        });
    }

    // 批量启动
    {
        let s = state.clone();
        actions.on_batch_start(move || {
            let ids = {
                let Ok(st) = s.lock() else {
                    crate::lock::poison("callbacks_container");
                    return;
                };
                st.batch.ids_sorted()
            };
            for id in ids {
                spawn_container_op(&s, &id, OpKind::Start);
            }
        });
    }

    // 批量停止
    {
        let s = state.clone();
        actions.on_batch_stop(move || {
            let ids = {
                let Ok(st) = s.lock() else {
                    crate::lock::poison("callbacks_container");
                    return;
                };
                st.batch.ids_sorted()
            };
            for id in ids {
                spawn_container_op(&s, &id, OpKind::Stop);
            }
        });
    }

    // 批量重启
    {
        let s = state.clone();
        actions.on_batch_restart(move || {
            let ids = {
                let Ok(st) = s.lock() else {
                    crate::lock::poison("callbacks_container");
                    return;
                };
                st.batch.ids_sorted()
            };
            for id in ids {
                spawn_container_op(&s, &id, OpKind::Restart);
            }
        });
    }

    // 批量删除 → 开确认弹窗（scope=1，data=逗号分隔 ids；确认回调在 bind_confirm_dialog 内统一分发执行）
    {
        let ui_a = ui.as_weak();
        let s = state.clone();
        actions.on_batch_remove(move || {
            let (ids, view) = {
                let Ok(st) = s.lock() else {
                    crate::lock::poison("callbacks_container");
                    return;
                };
                (st.batch.ids_sorted(), st.view)
            };
            if ids.is_empty() {
                return;
            }
            let Some(ui) = ui_a.upgrade() else { return };
            let joined = ids.join(",");
            let count = ids.len();
            let (kind, body, title) = match view {
                1 => (
                    "image",
                    trf("Remove {0} image(s)?", &[&count.to_string()]),
                    "Remove images".to_string(),
                ),
                2 => (
                    "network",
                    trf("Remove {0} network(s)?", &[&count.to_string()]),
                    "Remove networks".to_string(),
                ),
                3 => (
                    "volume",
                    trf("Remove {0} volume(s)?", &[&count.to_string()]),
                    "Remove volumes".to_string(),
                ),
                _ => (
                    "container",
                    trf("Remove {0} container(s)?", &[&count.to_string()]),
                    "Remove containers".to_string(),
                ),
            };
            let _ = kind;
            ui.set_confirm_scope(1);
            ui.set_confirm_data(SharedString::from(joined));
            ui.set_confirm_title(SharedString::from(title));
            ui.set_confirm_body(SharedString::from(body));
            ui.set_confirm_primary(SharedString::from("Remove"));
            ui.set_confirm_open(true);
        });
    }
}

/// 单容器操作类型（批量 / 分组操作共用）
pub(crate) enum OpKind {
    Start,
    Stop,
    Restart,
    Remove,
}

/// 对单个容器派发操作（供批量操作与分组操作复用）
pub(crate) fn spawn_container_op(s: &SharedState, id: &str, op: OpKind) {
    let (rt_handle, tx) = {
        let Ok(st) = s.lock() else {
            crate::lock::poison("callbacks_container");
            return;
        };
        (st.rt.handle().clone(), st.tx.clone())
    };
    let id = id.to_string();
    rt_handle.spawn(async move {
        let (desc, result) = match op {
            OpKind::Start => (trf("Start {0}", &[&id]), docker::start_container(&id).await),
            OpKind::Stop => (trf("Stop {0}", &[&id]), docker::stop_container(&id).await),
            OpKind::Restart => (
                trf("Restart {0}", &[&id]),
                docker::restart_container(&id).await,
            ),
            OpKind::Remove => (
                trf("Remove {0}", &[&id]),
                docker::remove_container(&id).await,
            ),
        };
        let _ = tx.send(Msg::ActionDone(desc, result));
    });
}
