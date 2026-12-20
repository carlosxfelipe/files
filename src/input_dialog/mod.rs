#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(target_os = "macos"))]
mod linux;

use gpui::App;

use crate::config::ColorScheme;

#[allow(clippy::too_many_arguments)]
pub fn open_native_input_dialog(
    title: &str,
    prompt: &str,
    action_label: &str,
    initial_text: &str,
    select_stem_only: bool,
    show_case_controls: bool,
    scheme: ColorScheme,
    cx: &mut App,
    on_confirm: impl FnOnce(String, &mut App) + 'static,
) {
    #[cfg(target_os = "macos")]
    macos::open_native_input_dialog(
        title,
        prompt,
        action_label,
        initial_text,
        select_stem_only,
        show_case_controls,
        scheme,
        cx,
        on_confirm,
    );

    #[cfg(not(target_os = "macos"))]
    linux::open_native_input_dialog(
        title,
        prompt,
        action_label,
        initial_text,
        select_stem_only,
        show_case_controls,
        scheme,
        cx,
        on_confirm,
    );
}
