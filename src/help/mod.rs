#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "macos"))]
mod linux;

use gpui::App;

#[cfg(target_os = "macos")]
use crate::app_state::AppState;

pub fn open_native_help_window(cx: &mut App) {
    #[cfg(target_os = "macos")]
    macos::open_native_help_window(cx);
    #[cfg(not(target_os = "macos"))]
    linux::open_native_help_window(cx);
}

pub fn sync_help_window_appearance(cx: &mut App) {
    #[cfg(target_os = "macos")]
    macos::sync_help_window_appearance(cx.global::<AppState>().settings.color_scheme);
    #[cfg(not(target_os = "macos"))]
    linux::sync_help_window_appearance(cx);
}
