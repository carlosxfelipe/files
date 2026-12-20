#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "macos"))]
mod linux;

use std::path::PathBuf;

use gpui::App;

#[cfg(target_os = "macos")]
use crate::app_state::AppState;

pub fn open_native_visible_columns_window(
    current_dir: Option<PathBuf>,
    subtitle: String,
    cx: &mut App,
) {
    #[cfg(target_os = "macos")]
    macos::open_native_visible_columns_window(current_dir, subtitle, cx);
    #[cfg(not(target_os = "macos"))]
    linux::open_native_visible_columns_window(current_dir, subtitle, cx);
}

pub fn sync_visible_columns_window(cx: &mut App) {
    #[cfg(target_os = "macos")]
    macos::sync_visible_columns_window(&cx.global::<AppState>().settings);
    #[cfg(not(target_os = "macos"))]
    linux::sync_visible_columns_window(cx);
}
