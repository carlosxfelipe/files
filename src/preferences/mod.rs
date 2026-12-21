#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "macos"))]
mod linux;

use gpui::App;

#[cfg(target_os = "macos")]
use crate::app_state::AppState;

pub fn open_native_preferences_window(cx: &mut App) {
    #[cfg(target_os = "macos")]
    macos::open_native_preferences_window(cx);
    #[cfg(not(target_os = "macos"))]
    linux::open_native_preferences_window(cx);
}

#[cfg(not(target_os = "macos"))]
pub fn open_shortcuts_in_preferences(cx: &mut App) {
    linux::open_shortcuts_in_preferences(cx);
}

#[cfg(not(target_os = "macos"))]
pub fn open_help_in_preferences(cx: &mut App) {
    linux::open_help_in_preferences(cx);
}

pub fn sync_preferences_window(cx: &mut App) {
    #[cfg(target_os = "macos")]
    macos::sync_preferences_window(&cx.global::<AppState>().settings);
    #[cfg(not(target_os = "macos"))]
    linux::sync_preferences_window(cx);
}
