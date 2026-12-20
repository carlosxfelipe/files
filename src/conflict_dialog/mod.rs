#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "macos"))]
mod linux;

use std::path::Path;

use gpui::App;

use crate::config::ColorScheme;
use crate::fs_ops::{ConflictAction, TransferKind};

pub fn open_native_conflict_dialog(
    name: &str,
    icon_path: &Path,
    is_dir: bool,
    kind: TransferKind,
    scheme: ColorScheme,
    cx: &mut App,
    on_resolve: impl FnOnce(Option<(ConflictAction, bool)>, &mut App) + 'static,
) {
    #[cfg(target_os = "macos")]
    macos::open_native_conflict_dialog(name, icon_path, is_dir, kind, scheme, cx, on_resolve);

    #[cfg(not(target_os = "macos"))]
    linux::open_native_conflict_dialog(name, icon_path, is_dir, kind, scheme, cx, on_resolve);
}
