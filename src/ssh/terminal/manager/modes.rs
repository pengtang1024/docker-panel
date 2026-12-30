use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use super::super::screen::TerminalScreen;

static LAST_SIZE: Mutex<Option<(u32, u32)>> = Mutex::new(None);
static FONT_SIZE: Mutex<f32> = Mutex::new(14.0);
static APP_CURSOR_KEYS: AtomicBool = AtomicBool::new(false);
static BRACKETED_PASTE: AtomicBool = AtomicBool::new(false);
static LAST_TEXT: Mutex<String> = Mutex::new(String::new());

pub(in crate::ssh::terminal) fn last_size() -> Option<(u32, u32)> {
    crate::lock::acquire(&LAST_SIZE, "terminal size").and_then(|size| *size)
}

pub(super) fn store_size(width: u32, height: u32) {
    if let Some(mut size) = crate::lock::acquire(&LAST_SIZE, "terminal size") {
        *size = Some((width, height));
    }
}

pub(in crate::ssh::terminal) fn font_size() -> f32 {
    crate::lock::acquire(&FONT_SIZE, "terminal font")
        .map(|size| *size)
        .unwrap_or(14.0)
}

pub(in crate::ssh::terminal) fn set_font_size(size: f32) {
    if let Some(mut current) = crate::lock::acquire(&FONT_SIZE, "terminal font") {
        *current = size;
    }
}

pub(in crate::ssh::terminal) fn publish_screen(screen: &TerminalScreen) {
    APP_CURSOR_KEYS.store(screen.app_cursor_keys(), Ordering::Relaxed);
    BRACKETED_PASTE.store(screen.bracketed_paste(), Ordering::Relaxed);
    if let Some(mut text) = crate::lock::acquire(&LAST_TEXT, "terminal text") {
        *text = screen.text();
    }
}

pub(in crate::ssh::terminal) fn reset_input_modes() {
    APP_CURSOR_KEYS.store(false, Ordering::Relaxed);
    BRACKETED_PASTE.store(false, Ordering::Relaxed);
}

pub fn app_cursor_keys() -> bool {
    APP_CURSOR_KEYS.load(Ordering::Relaxed)
}

pub fn bracketed_paste() -> bool {
    BRACKETED_PASTE.load(Ordering::Relaxed)
}

pub fn screen_text() -> String {
    crate::lock::acquire(&LAST_TEXT, "terminal text")
        .map(|text| text.clone())
        .unwrap_or_default()
}
