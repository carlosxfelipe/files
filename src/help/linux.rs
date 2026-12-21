use gpui::App;

pub fn open_native_help_window(cx: &mut App) {
    crate::preferences::open_help_in_preferences(cx);
}

pub fn sync_help_window_appearance(cx: &mut App) {
    crate::preferences::sync_preferences_window(cx);
}
