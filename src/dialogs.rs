use std::path::PathBuf;

use gpui::{
    Context, ExternalPaths, FocusHandle, Focusable, KeyDownEvent, MouseButton, PathPromptOptions,
    WeakEntity, Window, div, img, prelude::*, svg,
};

use crate::app_state::{
    AppState, HELP_REPO_URL, activate_and_deminiaturize, notify_all_windows_user_data, sp,
    spawn_new_window,
};
use crate::assets::{ADWAITA_FOLDER_ICONS, FOLDER_COLOR_SWATCHES, resolve_adwaita_folder_icon};
use crate::config::CustomFolderIcon;
use crate::fs_model::{FileEntry, PlaceKind, format_size, format_timestamp};
use crate::fs_ops::calculate_folder_stats;
use crate::i18n::tr;
use crate::thumbnails::{
    app_icon_key, custom_image_thumb_key, existing_cached_thumbnail, finder_folder_icon_key,
    generate_app_icon_thumbnail, generate_custom_image_thumbnail, is_supported_custom_icon_image,
    needs_raster_cache,
};
use crate::window::FilesWindow;

#[cfg(target_os = "macos")]
pub struct ShortcutsWindow {
    focus_handle: FocusHandle,
}

#[cfg(target_os = "macos")]
impl ShortcutsWindow {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();
        Self { focus_handle }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, _cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        if ks.key == "escape" || (crate::app_state::is_secondary_modifier(&ks.modifiers) && ks.key == "w") {
            window.remove_window();
        }
    }
}

#[cfg(target_os = "macos")]
impl Focusable for ShortcutsWindow {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

#[cfg(target_os = "macos")]
impl Render for ShortcutsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppState>().theme_for(window.appearance());
        let kbd_bg = theme.text.opacity(0.09);

        #[cfg(target_os = "macos")]
        let sections: &[(&str, &[(&str, &str)])] = &[
            (
                tr("General"),
                &[
                    (tr("New Tab"), "⌘T"),
                    (tr("New Window"), "⌘N"),
                    (tr("Close Tab"), "⌘W"),
                    (tr("Toggle Sidebar"), "F9"),
                    (tr("Preferences"), "⌘,"),
                    (tr("Keyboard Shortcuts"), "⌘/"),
                    (tr("Help"), "F1"),
                ],
            ),
            (
                tr("Navigation"),
                &[
                    (tr("Go Back"), "⌘["),
                    (tr("Go Forward"), "⌘]"),
                    (tr("Parent Folder"), "⌘↑"),
                    (tr("Home"), "⌘⇧H"),
                    (tr("Enter Location"), "⌘L"),
                    (tr("Search"), "⌘F"),
                    (tr("Reload"), "⌘R / F5"),
                ],
            ),
            (
                tr("View"),
                &[
                    (tr("Grid View"), "⌘1"),
                    (tr("List View"), "⌘2"),
                    (tr("Show Hidden Files"), "⌘H"),
                    (tr("Zoom In"), "⌘+"),
                    (tr("Zoom Out"), "⌘-"),
                    (tr("Reset Zoom"), "⌘0"),
                ],
            ),
            (
                tr("Editing"),
                &[
                    (tr("Undo"), "⌘Z"),
                    (tr("Redo"), "⇧⌘Z"),
                    (tr("New Folder"), "⌘⇧N"),
                    (tr("Rename"), "F2"),
                    (tr("Copy"), "⌘C"),
                    (tr("Cut"), "⌘X"),
                    (tr("Paste"), "⌘V"),
                    (tr("Duplicate"), "⌘D"),
                    (tr("Select All"), "⌘A"),
                    (tr("Move to Trash"), "⌘⌫"),
                    (tr("Delete Permanently"), "Shift+Delete"),
                    (tr("Properties"), "⌘I"),
                ],
            ),
        ];

        #[cfg(not(target_os = "macos"))]
        let sections: &[(&str, &[(&str, &str)])] = &[
            (
                tr("General"),
                &[
                    (tr("New Tab"), "Ctrl+T"),
                    (tr("New Window"), "Ctrl+N"),
                    (tr("Close Tab"), "Ctrl+W"),
                    (tr("Toggle Sidebar"), "F9"),
                    (tr("Preferences"), "Ctrl+,"),
                    (tr("Keyboard Shortcuts"), "Ctrl+?"),
                    (tr("Help"), "F1"),
                ],
            ),
            (
                tr("Navigation"),
                &[
                    (tr("Go Back"), "Alt+←"),
                    (tr("Go Forward"), "Alt+→"),
                    (tr("Parent Folder"), "Alt+↑"),
                    (tr("Home"), "Alt+Home"),
                    (tr("Enter Location"), "Ctrl+L"),
                    (tr("Search"), "Ctrl+F"),
                    (tr("Reload"), "Ctrl+R / F5"),
                ],
            ),
            (
                tr("View"),
                &[
                    (tr("Grid View"), "Ctrl+1"),
                    (tr("List View"), "Ctrl+2"),
                    (tr("Show Hidden Files"), "Ctrl+H"),
                    (tr("Zoom In"), "Ctrl++"),
                    (tr("Zoom Out"), "Ctrl+-"),
                    (tr("Reset Zoom"), "Ctrl+0"),
                ],
            ),
            (
                tr("Editing"),
                &[
                    (tr("Undo"), "Ctrl+Z"),
                    (tr("Redo"), "Ctrl+Shift+Z"),
                    (tr("New Folder"), "Ctrl+Shift+N"),
                    (tr("Rename"), "F2"),
                    (tr("Copy"), "Ctrl+C"),
                    (tr("Cut"), "Ctrl+X"),
                    (tr("Paste"), "Ctrl+V"),
                    (tr("Duplicate"), "Ctrl+D"),
                    (tr("Select All"), "Ctrl+A"),
                    (tr("Move to Trash"), "Delete"),
                    (tr("Delete Permanently"), "Shift+Delete"),
                    (tr("Properties"), "Ctrl+I / Alt+Enter"),
                ],
            ),
        ];

        div()
            .id("shortcuts-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .bg(theme.window_bg)
            .text_color(theme.text)
            .overflow_y_scroll()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .children(sections.iter().map(|(section_title, rows)| {
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .child(*section_title),
                    )
                    .child(
                        div()
                            .rounded_lg()
                            .bg(theme.card_bg)
                            .border_1()
                            .border_color(theme.border)
                            .flex()
                            .flex_col()
                            .children(rows.iter().enumerate().map(|(idx, (label, shortcut))| {
                                let mut row = div()
                                    .px_3()
                                    .py_2()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .text_sm();
                                if idx > 0 {
                                    row = row.border_t_1().border_color(theme.subtle_border);
                                }
                                row.child(*label).child(
                                    div()
                                        .px_2()
                                        .py(sp(2.0))
                                        .rounded_md()
                                        .bg(kbd_bg)
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child(*shortcut),
                                )
                            })),
                    )
            }))
    }
}

pub struct AboutWindow {
    focus_handle: FocusHandle,
}

impl AboutWindow {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();
        Self { focus_handle }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, _cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        if ks.key == "escape" || (crate::app_state::is_secondary_modifier(&ks.modifiers) && ks.key == "w") {
            window.remove_window();
        }
    }
}

impl Focusable for AboutWindow {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for AboutWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppState>().theme_for(window.appearance());

        div()
            .id("about-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .bg(theme.window_bg)
            .text_color(theme.text)
            .p_6()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .child(img("icons/app.svg").size(sp(72.0)))
            .child(
                div()
                    .text_xl()
                    .font_weight(gpui::FontWeight::BOLD)
                    .child(tr("Files")),
            )
            .child(
                div()
                    .px_2p5()
                    .py_0p5()
                    .rounded_full()
                    .bg(theme.accent.opacity(0.18))
                    .text_color(theme.accent)
                    .text_xs()
                    .child(format!("v{} · Rust + GPUI", env!("CARGO_PKG_VERSION"))),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .text_center()
                    .child(tr("Access and organize files")),
            )
            .child(
                div()
                    .id("about-repo")
                    .mt_1()
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .bg(theme.text.opacity(0.08))
                    .hover(|s| s.bg(theme.text.opacity(0.14)))
                    .cursor_pointer()
                    .text_xs()
                    .text_color(theme.accent)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, _| {
                        let _ = open::that_detached(HELP_REPO_URL);
                    })
                    .child("github.com/carlosxfelipe/files"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .text_center()
                    .child("Inspired by GNOME Files (Nautilus 51) · GPL-3.0-or-later"),
            )
    }
}

pub struct PropertiesWindow {
    focus_handle: FocusHandle,
    entry: FileEntry,
    folder_stats: Option<(u64, usize)>,
    parent_window: Option<WeakEntity<FilesWindow>>,
    icon_picker_open: bool,
    cached_icon_png: Option<PathBuf>,
    icon_error: Option<String>,
}

#[cfg(target_os = "macos")]
fn hide_min_zoom_traffic_lights(window: &mut Window) {
    use objc2_app_kit::{NSView, NSWindowButton};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    if let Ok(handle) = window.window_handle()
        && let RawWindowHandle::AppKit(appkit) = handle.as_raw()
    {
        // SAFETY: GPUI's AppKitWindowHandle.ns_view points to a valid NSView on the main thread.
        let ns_view = unsafe { appkit.ns_view.cast::<NSView>().as_ref() };
        if let Some(ns_window) = ns_view.window() {
            for btn_kind in [NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton] {
                if let Some(btn) = ns_window.standardWindowButton(btn_kind) {
                    btn.setHidden(true);
                }
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn hide_min_zoom_traffic_lights(_window: &mut Window) {}

impl PropertiesWindow {
    pub fn new(
        entry: FileEntry,
        parent_window: Option<WeakEntity<FilesWindow>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        hide_min_zoom_traffic_lights(window);
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();

        if entry.is_dir {
            let target_path = entry.path.clone();
            cx.spawn(async move |weak, cx| {
                let stats = cx
                    .background_executor()
                    .spawn(async move { calculate_folder_stats(&target_path) })
                    .await;
                let _ = weak.update(cx, |this, cx| {
                    this.folder_stats = Some(stats);
                    cx.notify();
                });
            })
            .detach();
        }

        let mut this = Self {
            focus_handle,
            entry,
            folder_stats: None,
            parent_window,
            icon_picker_open: false,
            cached_icon_png: None,
            icon_error: None,
        };
        this.refresh_cached_icon(cx);
        this
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, _cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        if ks.key == "escape" || (crate::app_state::is_secondary_modifier(&ks.modifiers) && ks.key == "w") {
            window.remove_window();
        }
    }

    pub fn refresh_star_from_state(&mut self, cx: &mut Context<Self>) {
        let in_user_data = cx
            .global::<AppState>()
            .user_data
            .starred
            .contains(&self.entry.path);
        self.entry.is_starred = in_user_data || self.entry.is_macos_tagged;
        self.refresh_cached_icon(cx);
        cx.notify();
    }

    fn refresh_cached_icon(&mut self, cx: &mut Context<Self>) {
        enum PropsIconTask {
            MacOs(crate::thumbnails::VideoThumbKey),
            CustomImage(crate::thumbnails::VideoThumbKey),
        }

        let (custom_icon, custom_color) = {
            let ud = &cx.global::<AppState>().user_data;
            (
                ud.custom_folder_icons.get(&self.entry.path).cloned(),
                ud.custom_folder_colors.get(&self.entry.path).cloned(),
            )
        };

        let task = if let Some(k) = app_icon_key(&self.entry) {
            Some(PropsIconTask::MacOs(k))
        } else if self.entry.is_dir {
            match custom_icon {
                Some(CustomFolderIcon::Image(img_path)) if needs_raster_cache(&img_path) => {
                    custom_image_thumb_key(&img_path).map(PropsIconTask::CustomImage)
                }
                Some(_) => None,
                None if custom_color.is_some() => None,
                None => finder_folder_icon_key(&self.entry).map(PropsIconTask::MacOs),
            }
        } else {
            None
        };

        let Some(task) = task else {
            self.cached_icon_png = None;
            return;
        };

        let (key, is_custom_img) = match task {
            PropsIconTask::MacOs(k) => (k, false),
            PropsIconTask::CustomImage(k) => (k, true),
        };
        if let Some(existing) = existing_cached_thumbnail(&key) {
            self.cached_icon_png = Some(existing);
            return;
        }
        self.cached_icon_png = None;
        cx.spawn(async move |weak, cx| {
            let png = cx
                .background_executor()
                .spawn(async move {
                    if is_custom_img {
                        generate_custom_image_thumbnail(&key)
                    } else {
                        generate_app_icon_thumbnail(&key)
                    }
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.cached_icon_png = png;
                cx.notify();
            });
        })
        .detach();
    }

    fn apply_custom_image_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if !is_supported_custom_icon_image(&path) {
            self.icon_error = Some(tr("You can only use local images as custom icons.").to_string());
            cx.notify();
            return;
        }
        self.icon_error = None;
        cx.global_mut::<AppState>()
            .user_data
            .set_custom_folder_icon(self.entry.path.clone(), CustomFolderIcon::Image(path));
        notify_all_windows_user_data(cx);
    }

    fn pick_custom_image(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr("Select Custom Icon").into()),
        });
        cx.spawn(async move |weak, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = weak.update(cx, |this, cx| {
                this.apply_custom_image_path(path, cx);
            });
        })
        .detach();
    }
}

impl Focusable for PropertiesWindow {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for PropertiesWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme, date_fmt, custom_icon, custom_color) = {
            let state = cx.global::<AppState>();
            (
                state.theme_for(window.appearance()),
                state.settings.date_format,
                state
                    .user_data
                    .custom_folder_icons
                    .get(&self.entry.path)
                    .cloned(),
                state
                    .user_data
                    .custom_folder_colors
                    .get(&self.entry.path)
                    .cloned(),
            )
        };
        let custom_hex = custom_color.as_deref();
        let entry = &self.entry;
        let is_app_bundle = entry.is_dir
            && entry
                .path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("app"));
        let can_customize_icon = entry.is_dir && !is_app_bundle;

        let (header_icon_src, header_icon_contain): (gpui::ImageSource, bool) = match &custom_icon {
            Some(CustomFolderIcon::Adwaita(asset)) => {
                if let Some(static_asset) = resolve_adwaita_folder_icon(asset) {
                    (
                        theme
                            .themed_icon_path_with_color(static_asset, custom_hex)
                            .into(),
                        false,
                    )
                } else {
                    (
                        theme
                            .themed_icon_path_with_color(entry.adwaita_icon_path(), custom_hex)
                            .into(),
                        false,
                    )
                }
            }
            Some(CustomFolderIcon::Image(img_path)) => {
                if needs_raster_cache(img_path) {
                    if let Some(ref cached) = self.cached_icon_png {
                        (cached.clone().into(), true)
                    } else {
                        (
                            theme
                                .themed_icon_path_with_color(entry.adwaita_icon_path(), custom_hex)
                                .into(),
                            false,
                        )
                    }
                } else if img_path.is_file() {
                    (img_path.clone().into(), true)
                } else {
                    (
                        theme
                            .themed_icon_path_with_color(entry.adwaita_icon_path(), custom_hex)
                            .into(),
                        false,
                    )
                }
            }
            None => {
                if custom_hex.is_some() {
                    (
                        theme
                            .themed_icon_path_with_color(entry.adwaita_icon_path(), custom_hex)
                            .into(),
                        false,
                    )
                } else if let Some(ref cached) = self.cached_icon_png {
                    (cached.clone().into(), true)
                } else {
                    (theme.themed_icon_path(entry.adwaita_icon_path()).into(), false)
                }
            }
        };
        let size_text = if entry.is_dir {
            match self.folder_stats {
                Some((bytes, count)) => {
                    format!("{} {}, {}", count, tr("items"), format_size(bytes))
                }
                None => tr("Calculating…").to_string(),
            }
        } else {
            format!("{} ({} B)", format_size(entry.size), entry.size)
        };

        let parent_path = entry.path.parent().map(|p| p.to_path_buf());
        let parent_label = parent_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "/".to_string());
        let star_path = entry.path.clone();
        let is_starred = entry.is_starred;
        let is_macos_tagged = entry.is_macos_tagged;
        let parent_window_for_star = self.parent_window.clone();
        let parent_window_for_nav = self.parent_window.clone();

        let adw_prop_row = |label: &'static str, val: String, first: bool| {
            let mut r = div().px_4().py_2p5().flex().flex_col().gap(sp(2.0));
            if !first {
                r = r.border_t_1().border_color(theme.subtle_border);
            }
            r.child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child(label),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.text)
                    .truncate()
                    .child(val),
            )
        };

        div()
            .id("properties-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .bg(theme.window_bg)
            .text_color(theme.text)
            .flex()
            .flex_col()
            .child(
                div()
                    .h(sp(40.0))
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_end()
                    .child(
                        div()
                            .id("props-star")
                            .cursor_pointer()
                            .size(sp(28.0))
                            .rounded_full()
                            .hover(|s| s.bg(theme.hover_bg))
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let updated_via_parent = parent_window_for_star
                                    .as_ref()
                                    .and_then(|w| {
                                        w.update(cx, |win, cx| {
                                            win.toggle_star_for_paths(
                                                std::slice::from_ref(&star_path),
                                                cx,
                                            );
                                        })
                                        .ok()
                                    })
                                    .is_some();
                                if !updated_via_parent {
                                    let user_data = &mut cx.global_mut::<AppState>().user_data;
                                    if user_data.starred.contains(&star_path) {
                                        user_data.starred.remove(&star_path);
                                    } else {
                                        user_data.starred.insert(star_path.clone());
                                    }
                                    user_data.save();
                                    notify_all_windows_user_data(cx);
                                }
                                let now_in_user_data = cx
                                    .global::<AppState>()
                                    .user_data
                                    .starred
                                    .contains(&star_path);
                                this.entry.is_starred = now_in_user_data || is_macos_tagged;
                                cx.notify();
                            }))
                            .child(
                                svg()
                                    .path(if is_starred {
                                        "icons/star-filled.svg"
                                    } else {
                                        "icons/star.svg"
                                    })
                                    .size(sp(15.0))
                                    .text_color(if is_starred {
                                        theme.star_color
                                    } else {
                                        theme.text_secondary
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .id("props-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .px_5()
                    .pb_5()
                    .flex()
                    .flex_col()
                    .gap_3p5()
                    .child(
                        div()
                            .pb_1()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_1p5()
                            .child(if can_customize_icon {
                                let drop_accent = theme.accent;
                                let mut icon_img = img(header_icon_src).size(sp(88.0));
                                if header_icon_contain {
                                    icon_img = icon_img.object_fit(gpui::ObjectFit::Contain);
                                }
                                div()
                                    .id("props-folder-icon")
                                    .cursor_pointer()
                                    .relative()
                                    .p_1p5()
                                    .rounded_xl()
                                    .border_1()
                                    .border_color(if self.icon_picker_open {
                                        theme.border
                                    } else {
                                        gpui::transparent_black()
                                    })
                                    .bg(if self.icon_picker_open {
                                        theme.hover_bg
                                    } else {
                                        gpui::transparent_black()
                                    })
                                    .hover(|s| s.bg(theme.hover_bg))
                                    .can_drop(|any, _, _| {
                                        any.downcast_ref::<ExternalPaths>().is_some_and(|ext| {
                                            ext.paths().len() == 1
                                                && is_supported_custom_icon_image(&ext.paths()[0])
                                        })
                                    })
                                    .drag_over::<ExternalPaths>(move |style, _, _, _| {
                                        style
                                            .bg(drop_accent.opacity(0.18))
                                            .border_color(drop_accent)
                                    })
                                    .on_drop(cx.listener(|this, ext: &ExternalPaths, _, cx| {
                                        if ext.paths().len() > 1 {
                                            this.icon_error = Some(
                                                tr("Please drop just one image to set a custom icon.")
                                                    .to_string(),
                                            );
                                            cx.notify();
                                            return;
                                        }
                                        if let Some(p) = ext.paths().first() {
                                            this.apply_custom_image_path(p.clone(), cx);
                                        }
                                    }))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.icon_picker_open = !this.icon_picker_open;
                                        this.icon_error = None;
                                        cx.notify();
                                    }))
                                    .child(icon_img)
                                    .child(
                                        div()
                                            .absolute()
                                            .bottom_1()
                                            .right_1()
                                            .size(sp(24.0))
                                            .rounded_full()
                                            .bg(theme.elevated_bg)
                                            .border_1()
                                            .border_color(theme.border)
                                            .shadow_sm()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                svg()
                                                    .path("icons/edit.svg")
                                                    .size(sp(12.0))
                                                    .text_color(theme.text_secondary),
                                            ),
                                    )
                                    .into_any_element()
                            } else {
                                let mut icon_img = img(header_icon_src).size(sp(88.0));
                                if header_icon_contain {
                                    icon_img = icon_img.object_fit(gpui::ObjectFit::Contain);
                                }
                                icon_img.into_any_element()
                            })
                            .child(
                                div()
                                    .mt_1()
                                    .text_lg()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_center()
                                    .max_w(sp(360.0))
                                    .truncate()
                                    .child(entry.name.clone()),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.text_secondary)
                                    .child(entry.type_description()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(size_text),
                            ),
                    )
                    .when(can_customize_icon && self.icon_picker_open, |d| {
                        let folder_path = entry.path.clone();
                        let has_custom = custom_icon.is_some() || custom_color.is_some();
                        let active_adwaita = match &custom_icon {
                            Some(CustomFolderIcon::Adwaita(a)) => Some(a.clone()),
                            _ => None,
                        };
                        let active_color = custom_color.clone();
                        let icon_err = self.icon_error.clone();
                        d.child(
                            div()
                                .rounded_xl()
                                .bg(theme.elevated_bg)
                                .border_1()
                                .border_color(theme.border)
                                .p_3()
                                .flex()
                                .flex_col()
                                .gap_2p5()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_muted)
                                        .child(tr("Folder Color")),
                                )
                                .child({
                                    let fp_def = folder_path.clone();
                                    let is_default_color = active_color.is_none();
                                    div()
                                        .flex()
                                        .items_center()
                                        .flex_wrap()
                                        .gap_2()
                                        .child(
                                            div()
                                                .id("props-color-default")
                                                .cursor_pointer()
                                                .size(sp(22.0))
                                                .rounded_full()
                                                .p(sp(2.0))
                                                .border_2()
                                                .border_color(if is_default_color {
                                                    theme.text
                                                } else {
                                                    gpui::transparent_black()
                                                })
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                    cx.stop_propagation();
                                                })
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.icon_error = None;
                                                    cx.global_mut::<AppState>()
                                                        .user_data
                                                        .clear_custom_folder_color(&fp_def);
                                                    notify_all_windows_user_data(cx);
                                                }))
                                                .child(
                                                    div()
                                                        .size_full()
                                                        .rounded_full()
                                                        .bg(theme.accent)
                                                        .border_1()
                                                        .border_color(theme.border),
                                                ),
                                        )
                                        .children(FOLDER_COLOR_SWATCHES.iter().enumerate().map(
                                            |(idx, &(hex, _label, rgb_hex))| {
                                                let selected = active_color.as_deref() == Some(hex);
                                                let fp = folder_path.clone();
                                                div()
                                                    .id(("props-color-opt", idx))
                                                    .cursor_pointer()
                                                    .size(sp(22.0))
                                                    .rounded_full()
                                                    .p(sp(2.0))
                                                    .border_2()
                                                    .border_color(if selected {
                                                        theme.text
                                                    } else {
                                                        gpui::transparent_black()
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        |_, _, cx| cx.stop_propagation(),
                                                    )
                                                    .on_click(cx.listener(
                                                        move |this, _, _, cx| {
                                                            this.icon_error = None;
                                                            cx.global_mut::<AppState>()
                                                                .user_data
                                                                .set_custom_folder_color(
                                                                    fp.clone(),
                                                                    hex.to_string(),
                                                                );
                                                            notify_all_windows_user_data(cx);
                                                        },
                                                    ))
                                                    .child(
                                                        div()
                                                            .size_full()
                                                            .rounded_full()
                                                            .bg(gpui::rgb(rgb_hex)),
                                                    )
                                            },
                                        ))
                                })
                                .child(
                                    div()
                                        .pt_1()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text_muted)
                                        .child(tr("Folder Icon")),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_wrap()
                                        .gap_1p5()
                                        .children(ADWAITA_FOLDER_ICONS.iter().enumerate().map(
                                            |(idx, &(asset, _label))| {
                                                let selected = active_adwaita.as_deref() == Some(asset);
                                                let fp = folder_path.clone();
                                                let swatch_hex = active_color.as_deref();
                                                div()
                                                    .id(("props-icon-opt", idx))
                                                    .cursor_pointer()
                                                    .size(sp(36.0))
                                                    .rounded_lg()
                                                    .border_1()
                                                    .border_color(if selected {
                                                        theme.selection_border
                                                    } else {
                                                        gpui::transparent_black()
                                                    })
                                                    .bg(if selected {
                                                        theme.selection_bg
                                                    } else {
                                                        gpui::transparent_black()
                                                    })
                                                    .hover(|s| {
                                                        if selected {
                                                            s
                                                        } else {
                                                            s.bg(theme.hover_bg)
                                                        }
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                        cx.stop_propagation();
                                                    })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.icon_error = None;
                                                        cx.global_mut::<AppState>()
                                                            .user_data
                                                            .set_custom_folder_icon(
                                                                fp.clone(),
                                                                CustomFolderIcon::Adwaita(
                                                                    asset.to_string(),
                                                                ),
                                                            );
                                                        notify_all_windows_user_data(cx);
                                                    }))
                                                    .child(
                                                        img(theme.themed_icon_path_with_color(
                                                            asset, swatch_hex,
                                                        ))
                                                        .size(sp(24.0)),
                                                    )
                                            },
                                        )),
                                )
                                .when_some(icon_err, |d, err| {
                                    d.child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.danger)
                                            .child(err),
                                    )
                                })
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .pt_1()
                                        .child(
                                            div()
                                                .id("props-choose-image")
                                                .cursor_pointer()
                                                .px_3()
                                                .py_1p5()
                                                .rounded_md()
                                                .bg(theme.accent)
                                                .hover(|s| s.opacity(0.9))
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(theme.accent_fg)
                                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                    cx.stop_propagation();
                                                })
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.pick_custom_image(cx);
                                                }))
                                                .child(tr("Choose Image…")),
                                        )
                                        .when(has_custom, |d| {
                                            let fp = folder_path.clone();
                                            d.child(
                                                div()
                                                    .id("props-reset-icon")
                                                    .cursor_pointer()
                                                    .px_3()
                                                    .py_1p5()
                                                    .rounded_md()
                                                    .border_1()
                                                    .border_color(theme.border)
                                                    .hover(|s| s.bg(theme.hover_bg))
                                                    .text_xs()
                                                    .text_color(theme.text)
                                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                        cx.stop_propagation();
                                                    })
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.icon_error = None;
                                                        cx.global_mut::<AppState>()
                                                            .user_data
                                                            .clear_custom_folder_icon(&fp);
                                                        notify_all_windows_user_data(cx);
                                                    }))
                                                    .child(tr("Remove Custom Icon")),
                                            )
                                        }),
                                ),
                        )
                    })
                    .child(
                        div()
                            .rounded_xl()
                            .bg(theme.elevated_bg)
                            .border_1()
                            .border_color(theme.border)
                            .px_4()
                            .py_2p5()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(sp(2.0))
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_muted)
                                            .child(tr("Parent Folder")),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(theme.text)
                                            .truncate()
                                            .child(parent_label),
                                    ),
                            )
                            .when_some(parent_path, |d, p| {
                                d.child(
                                    div()
                                        .id("props-open-parent")
                                        .cursor_pointer()
                                        .size(sp(28.0))
                                        .rounded_md()
                                        .hover(|s| s.bg(theme.hover_bg))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation();
                                        })
                                        .on_click(cx.listener(move |_, _, window, cx| {
                                            let navigated = parent_window_for_nav
                                                .as_ref()
                                                .and_then(|w| {
                                                    w.update(cx, |win, cx| {
                                                        win.navigate_to(
                                                            PlaceKind::Directory(p.clone()),
                                                            cx,
                                                        );
                                                    })
                                                    .ok()
                                                })
                                                .is_some();
                                            if navigated {
                                                if let Some(ref pw) = parent_window_for_nav {
                                                    let target_id = pw.entity_id();
                                                    for handle in cx.windows() {
                                                        if let Some(w) =
                                                            handle.downcast::<FilesWindow>()
                                                            && w.entity(cx).is_ok_and(|e| {
                                                                e.entity_id() == target_id
                                                            })
                                                        {
                                                            let _ = w.update(cx, |_, win, _| {
                                                                activate_and_deminiaturize(win);
                                                            });
                                                            break;
                                                        }
                                                    }
                                                }
                                            } else {
                                                spawn_new_window(
                                                    PlaceKind::Directory(p.clone()),
                                                    None,
                                                    cx,
                                                );
                                            }
                                            window.remove_window();
                                        }))
                                        .child(
                                            svg()
                                                .path("icons/folder.svg")
                                                .size(sp(15.0))
                                                .text_color(theme.text_secondary),
                                        ),
                                )
                            }),
                    )
                    .child(
                        div()
                            .rounded_xl()
                            .bg(theme.elevated_bg)
                            .border_1()
                            .border_color(theme.border)
                            .flex()
                            .flex_col()
                            .child(adw_prop_row(
                                tr("Accessed"),
                                format_timestamp(entry.accessed, date_fmt),
                                true,
                            ))
                            .child(adw_prop_row(
                                tr("Modified"),
                                format_timestamp(entry.modified, date_fmt),
                                false,
                            ))
                            .child(adw_prop_row(
                                tr("Created"),
                                format_timestamp(entry.created, date_fmt),
                                false,
                            )),
                    )
                    .child(
                        div()
                            .rounded_xl()
                            .bg(theme.elevated_bg)
                            .border_1()
                            .border_color(theme.border)
                            .px_4()
                            .py_2p5()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.text)
                                    .child(tr("Permissions")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(format!(
                                        "{} ({}:{})",
                                        entry.permissions_text, entry.owner, entry.group
                                    )),
                            ),
                    ),
            )
    }
}

