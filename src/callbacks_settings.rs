//! 设置弹窗回调：开关弹窗 / 显式设置主题（0=跟随系统 1=浅色 2=深色）。
//!
//! 从 callbacks.rs 拆出（R2：单文件正文 ≤300 行）。

use slint::ComponentHandle;

use crate::slint_gen::*;
use crate::ui_state::SharedState;

pub fn bind_settings(ui: &MainWindow, actions: &AppActions, state: &SharedState) {
    {
        let ui_q = ui.as_weak();
        actions.on_settings_open(move || {
            if let Some(ui) = ui_q.upgrade() {
                ui.global::<SettingsState>().set_open(true);
            }
        });
    }

    {
        let ui_q = ui.as_weak();
        actions.on_settings_close(move || {
            if let Some(ui) = ui_q.upgrade() {
                ui.global::<SettingsState>().set_open(false);
            }
        });
    }

    // 界面语言实时切换：生效于 Slint @tr 与 Rust t()，并持久化到 config.json。
    {
        let ui_q = ui.as_weak();
        let s = state.clone();
        actions.on_set_language(move |v: slint::SharedString| {
            let pref = v.to_string();
            if pref != "auto"
                && pref != "en"
                && !crate::i18n::SUPPORTED_LOCALES.contains(&pref.as_str())
            {
                return;
            }
            crate::i18n::apply_to_ui(&pref);
            if let Some(ui) = ui_q.upgrade() {
                ui.global::<SettingsState>()
                    .set_language(slint::SharedString::from(pref.as_str()));
            }
            if let Some(mut st) = crate::lock::acquire(&s, "callbacks_settings::language") {
                st.language = pref;
                st.persist();
            }
        });
    }

    {
        let ui_q = ui.as_weak();
        let s = state.clone();
        actions.on_set_theme(move |v: i32| {
            let Some(ui) = ui_q.upgrade() else { return };
            if !(0..=2).contains(&v) {
                return;
            }
            ui.set_theme_mode(v);
            if let Some(mut st) = crate::lock::acquire(&s, "callbacks_settings") {
                st.theme = v as i64;
                st.persist();
            }
        });
    }
}
