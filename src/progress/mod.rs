#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "macos"))]
mod linux;

use gpui::App;

use crate::config::ColorScheme;
use crate::fs_ops::TransferProgress;

pub fn begin_transfer_progress(scheme: ColorScheme, cx: &mut App) {
    #[cfg(target_os = "macos")]
    {
        let _ = cx;
        macos::begin_transfer_progress(scheme);
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux::begin_transfer_progress(scheme, cx);
    }
}

pub fn update_transfer_progress(p: &TransferProgress, scheme: ColorScheme, cx: &mut App) {
    #[cfg(target_os = "macos")]
    {
        let _ = cx;
        macos::update_transfer_progress(p, scheme);
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux::update_transfer_progress(p, scheme, cx);
    }
}

pub fn finish_transfer_progress(cx: &mut App) {
    #[cfg(target_os = "macos")]
    {
        let _ = cx;
        macos::finish_transfer_progress();
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux::finish_transfer_progress(cx);
    }
}
