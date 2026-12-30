//! 统一删除/危险操作确认弹窗的确认/取消绑定。
//! 所有删除入口都只负责「写 confirm_* 根属性 + confirm_open=true」，
//! 实际删除统一在这里根据 confirm_scope + confirm_data + view 分发执行。

use slint::{ComponentHandle, SharedString};

use crate::docker;
use crate::i18n::trf;
use crate::models::Msg;
use crate::slint_gen::{AppActions, MainWindow};
use crate::ui_state::SharedState;

pub(super) fn bind_confirm_dialog(ui: &MainWindow, actions: &AppActions, state: &SharedState) {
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
