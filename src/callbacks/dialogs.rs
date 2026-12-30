//! 拉取 / 清理弹窗回调

use slint::{ComponentHandle, SharedString};

use crate::docker;
use crate::models::Msg;
use crate::slint_gen::{AppActions, MainWindow};
use crate::ui_state::SharedState;

pub(super) fn bind_pull_dialog(_ui: &MainWindow, actions: &AppActions, state: &SharedState) {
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

pub(super) fn bind_cleanup_dialog(_ui: &MainWindow, actions: &AppActions, state: &SharedState) {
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
