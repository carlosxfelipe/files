#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "macos"))]
mod linux;

use std::path::PathBuf;

use gpui::{App, Window};

pub fn is_visible() -> bool {
    #[cfg(target_os = "macos")]
    {
        macos::is_visible()
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux::is_visible()
    }
}

pub fn toggle(
    window: &Window,
    paths: &[PathBuf],
    step_tx: &async_channel::Sender<isize>,
    cx: &mut App,
) {
    #[cfg(target_os = "macos")]
    {
        let _ = cx;
        macos::toggle(window, paths, step_tx);
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux::toggle(window, paths, step_tx, cx);
    }
}

pub fn update_if_visible(
    paths: &[PathBuf],
    step_tx: Option<&async_channel::Sender<isize>>,
    cx: &mut App,
) {
    #[cfg(target_os = "macos")]
    {
        let _ = cx;
        macos::update_if_visible(paths, step_tx);
    }
    #[cfg(not(target_os = "macos"))]
    {
        linux::update_if_visible(paths, step_tx, cx);
    }
}
