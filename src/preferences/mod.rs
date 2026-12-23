use std::cell::RefCell;

use gpui::{
    AnyElement, App, Bounds, Context, Decorations, FocusHandle, Focusable, Hsla, KeyDownEvent,
    Length, Window, WindowBounds, WindowHandle, WindowKind, WindowOptions, div, img, prelude::*,
    px, size, svg,
};

use crate::app_state::{
    AppState, HELP_REPO_URL, activate_and_deminiaturize, apply_window_text_scale,
    base_window_options, is_secondary_modifier, notify_all_windows_settings, sp,
};
use crate::config::{ClickPolicy, ColorScheme, DateFormat, QuickAccessItem, SortBy, ViewKind};
use crate::i18n::tr;
use crate::theme::AdwaitaTheme;
use crate::window::{
    apply_csd_border_and_radii, client_corner_radii, client_tiling, render_csd_drag_layer,
    render_resize_handles, render_window_control_buttons, sync_linux_client_corners,
};

const RUST_URL: &str = "https://www.rust-lang.org/";
const GPUI_URL: &str = "https://www.gpui.rs/";

thread_local! {
    static PREFS_WINDOW: RefCell<Option<WindowHandle<PreferencesWindow>>> = const { RefCell::new(None) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefsTab {
    Appearance,
    General,
    QuickAccess,
    Shortcuts,
    Help,
    About,
}

#[derive(Clone, Copy)]
struct PrefsTheme {
    sidebar_bg: Hsla,
    content_bg: Hsla,
    card_bg: Hsla,
    text: Hsla,
    text_muted: Hsla,
    border: Hsla,
    hover_bg: Hsla,
    active_bg: Hsla,
    accent: Hsla,
    accent_fg: Hsla,
}

impl PrefsTheme {
    fn from_adwaita(theme: &AdwaitaTheme) -> Self {
        #[cfg(target_os = "macos")]
        {
            use gpui::rgb;

            let (sidebar_bg, content_bg, card_bg, text, hover_bg, active_bg, border_opacity) =
                if theme.is_dark {
                    (
                        Hsla::from(rgb(0x262626)).opacity(0.68),
                        rgb(0x1e1e1e).into(),
                        rgb(0x2c2c2e).into(),
                        rgb(0xf5f5f7).into(),
                        gpui::white().opacity(0.07),
                        gpui::white().opacity(0.12),
                        0.09,
                    )
                } else {
                    (
                        Hsla::from(rgb(0xececef)).opacity(0.68),
                        rgb(0xf5f5f7).into(),
                        rgb(0xffffff).into(),
                        rgb(0x1d1d1f).into(),
                        gpui::black().opacity(0.055),
                        gpui::black().opacity(0.095),
                        0.08,
                    )
                };
            Self {
                sidebar_bg,
                content_bg,
                card_bg,
                text,
                text_muted: text.opacity(0.58),
                border: text.opacity(border_opacity),
                hover_bg,
                active_bg,
                accent: theme.accent,
                accent_fg: theme.accent_fg,
            }
        }

        #[cfg(not(target_os = "macos"))]
        {
            Self {
                sidebar_bg: theme.sidebar_bg,
                content_bg: theme.window_bg,
                card_bg: if theme.is_dark {
                    theme.card_bg
                } else {
                    theme.elevated_bg
                },
                text: theme.text,
                text_muted: theme.text_muted,
                border: theme.border,
                hover_bg: theme.hover_bg,
                active_bg: theme.active_bg,
                accent: theme.accent,
                accent_fg: theme.accent_fg,
            }
        }
    }
}

struct PreferencesWindow {
    focus_handle: FocusHandle,
    active_tab: PrefsTab,
}

impl PreferencesWindow {
    fn new(initial_tab: PrefsTab, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();
        cx.observe_button_layout_changed(window, |_, _, cx| cx.notify())
            .detach();
        Self {
            focus_handle,
            active_tab: initial_tab,
        }
    }

    fn set_tab(&mut self, tab: PrefsTab, cx: &mut Context<Self>) {
        if self.active_tab != tab {
            self.active_tab = tab;
            cx.notify();
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, _cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        if ks.key == "escape" || (is_secondary_modifier(&ks.modifiers) && ks.key == "w") {
            window.remove_window();
        }
    }

    fn render_switch(
        id: &'static str,
        checked: bool,
        theme: &PrefsTheme,
        on_toggle: impl Fn(&mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id(id)
            .flex_shrink_0()
            .w(sp(40.0))
            .h(sp(22.0))
            .p(sp(2.0))
            .rounded_full()
            .bg(if checked {
                theme.accent
            } else {
                theme.text.opacity(0.20)
            })
            .when(!checked, |d| d.hover(|s| s.bg(theme.text.opacity(0.28))))
            .when(checked, |d| d.hover(|s| s.bg(theme.accent.opacity(0.88))))
            .cursor_pointer()
            .flex()
            .items_center()
            .when(checked, |d| d.justify_end())
            .when(!checked, |d| d.justify_start())
            .on_click(cx.listener(move |_, _, _, cx| {
                on_toggle(cx);
                notify_all_windows_settings(cx);
                cx.notify();
            }))
            .child(
                div()
                    .size(sp(18.0))
                    .rounded_full()
                    .bg(gpui::white())
                    .shadow_sm(),
            )
            .into_any_element()
    }

    fn render_segmented<T: Copy + PartialEq + 'static>(
        id_prefix: &'static str,
        options: &[(&'static str, T)],
        current: T,
        theme: &PrefsTheme,
        on_select: impl Fn(T, &mut App) + Copy + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_wrap()
            .justify_end()
            .max_w_full()
            .items_center()
            .gap_1p5()
            .children(options.iter().enumerate().map(|(i, &(label, val))| {
                let selected = val == current;
                div()
                    .id((id_prefix, i))
                    .px_2p5()
                    .py_1()
                    .rounded_md()
                    .text_xs()
                    .font_weight(if selected {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .bg(if selected {
                        theme.accent
                    } else {
                        theme.text.opacity(0.08)
                    })
                    .text_color(if selected {
                        theme.accent_fg
                    } else {
                        theme.text
                    })
                    .cursor_pointer()
                    .when(!selected, |d| d.hover(|s| s.bg(theme.text.opacity(0.16))))
                    .when(selected, |d| d.hover(|s| s.bg(theme.accent.opacity(0.88))))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        on_select(val, cx);
                        notify_all_windows_settings(cx);
                        cx.notify();
                    }))
                    .child(label)
            }))
            .into_any_element()
    }

    fn render_row(
        title: &'static str,
        subtitle: Option<&'static str>,
        control: AnyElement,
        theme: &PrefsTheme,
    ) -> AnyElement {
        div()
            .w_full()
            .px_4()
            .py_2p5()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(div().text_sm().text_color(theme.text).child(title))
                    .when_some(subtitle, |d, sub| {
                        d.child(div().text_xs().text_color(theme.text_muted).child(sub))
                    }),
            )
            .child(control)
            .into_any_element()
    }

    fn render_section(
        title: &'static str,
        rows: Vec<AnyElement>,
        theme: &PrefsTheme,
    ) -> AnyElement {
        let mut card_children: Vec<AnyElement> = Vec::new();
        for (i, row) in rows.into_iter().enumerate() {
            if i > 0 {
                card_children.push(
                    div()
                        .w_full()
                        .h(px(1.0))
                        .bg(theme.border)
                        .into_any_element(),
                );
            }
            card_children.push(row);
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_muted)
                    .child(title),
            )
            .child(
                div()
                    .w_full()
                    .rounded_lg()
                    .bg(theme.card_bg)
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .children(card_children),
            )
            .into_any_element()
    }

    fn render_appearance(&self, theme: &PrefsTheme, cx: &mut Context<Self>) -> impl IntoElement {
        let s = cx.global::<AppState>().settings.clone();
        div().flex().flex_col().gap_5().child(Self::render_section(
            tr("Appearance"),
            vec![
                Self::render_row(
                    tr("Style"),
                    None,
                    Self::render_segmented(
                        "pref-style",
                        &[
                            (tr("System"), ColorScheme::System),
                            (tr("Light"), ColorScheme::Light),
                            (tr("Dark"), ColorScheme::Dark),
                        ],
                        s.color_scheme,
                        theme,
                        |v, cx| cx.global_mut::<AppState>().settings.color_scheme = v,
                        cx,
                    ),
                    theme,
                ),
                Self::render_row(
                    tr("Default View"),
                    None,
                    Self::render_segmented(
                        "pref-view",
                        &[(tr("Grid"), ViewKind::Grid), (tr("List"), ViewKind::List)],
                        s.default_view,
                        theme,
                        |v, cx| cx.global_mut::<AppState>().settings.default_view = v,
                        cx,
                    ),
                    theme,
                ),
                Self::render_row(
                    tr("Show Thumbnails"),
                    Some(tr("Preview image files directly in Grid View")),
                    Self::render_switch(
                        "pref-thumbs",
                        s.show_image_thumbnails,
                        theme,
                        |cx| {
                            let cur = cx.global::<AppState>().settings.show_image_thumbnails;
                            cx.global_mut::<AppState>().settings.show_image_thumbnails = !cur;
                        },
                        cx,
                    ),
                    theme,
                ),
            ],
            theme,
        ))
    }

    fn render_general(&self, theme: &PrefsTheme, cx: &mut Context<Self>) -> impl IntoElement {
        let s = cx.global::<AppState>().settings.clone();
        let general_section = Self::render_section(
            tr("General"),
            vec![
                Self::render_row(
                    tr("Sort Folders Before Files"),
                    None,
                    Self::render_switch(
                        "pref-folders-first",
                        s.folders_first,
                        theme,
                        |cx| {
                            let cur = cx.global::<AppState>().settings.folders_first;
                            cx.global_mut::<AppState>().settings.folders_first = !cur;
                        },
                        cx,
                    ),
                    theme,
                ),
                Self::render_row(
                    tr("Show Hidden Files"),
                    None,
                    Self::render_switch(
                        "pref-hidden",
                        s.show_hidden,
                        theme,
                        |cx| {
                            let cur = cx.global::<AppState>().settings.show_hidden;
                            cx.global_mut::<AppState>().settings.show_hidden = !cur;
                        },
                        cx,
                    ),
                    theme,
                ),
                Self::render_row(
                    tr("Default Sort Order"),
                    None,
                    Self::render_segmented(
                        "pref-sort",
                        &[
                            (tr("Name"), SortBy::Name),
                            (tr("Size"), SortBy::Size),
                            (tr("Type"), SortBy::Type),
                            (tr("Modified"), SortBy::Modified),
                        ],
                        s.sort_by,
                        theme,
                        |v, cx| cx.global_mut::<AppState>().settings.sort_by = v,
                        cx,
                    ),
                    theme,
                ),
                Self::render_row(
                    tr("Action to Open Items"),
                    None,
                    Self::render_segmented(
                        "pref-click",
                        &[
                            (tr("Single Click"), ClickPolicy::Single),
                            (tr("Double Click"), ClickPolicy::Double),
                        ],
                        s.click_policy,
                        theme,
                        |v, cx| cx.global_mut::<AppState>().settings.click_policy = v,
                        cx,
                    ),
                    theme,
                ),
                Self::render_row(
                    tr("Date and Time Format"),
                    None,
                    Self::render_segmented(
                        "pref-date",
                        &[
                            (tr("Simple"), DateFormat::Simple),
                            (tr("Detailed"), DateFormat::Detailed),
                        ],
                        s.date_format,
                        theme,
                        |v, cx| cx.global_mut::<AppState>().settings.date_format = v,
                        cx,
                    ),
                    theme,
                ),
            ],
            theme,
        );

        let search_section = Self::render_section(
            tr("Search and Behavior"),
            vec![
                Self::render_row(
                    tr("Search in Subfolders"),
                    None,
                    Self::render_switch(
                        "pref-recursive",
                        s.recursive_search,
                        theme,
                        |cx| {
                            let cur = cx.global::<AppState>().settings.recursive_search;
                            cx.global_mut::<AppState>().settings.recursive_search = !cur;
                        },
                        cx,
                    ),
                    theme,
                ),
                Self::render_row(
                    tr("Always Use Location Entry"),
                    Some(tr("Show editable path bar instead of breadcrumb buttons")),
                    Self::render_switch(
                        "pref-location-entry",
                        s.always_use_location_entry,
                        theme,
                        |cx| {
                            let cur = cx.global::<AppState>().settings.always_use_location_entry;
                            cx.global_mut::<AppState>()
                                .settings
                                .always_use_location_entry = !cur;
                        },
                        cx,
                    ),
                    theme,
                ),
                Self::render_row(
                    tr("Confirm Permanent Deletion"),
                    None,
                    Self::render_switch(
                        "pref-confirm-del",
                        s.confirm_delete_permanently,
                        theme,
                        |cx| {
                            let cur = cx.global::<AppState>().settings.confirm_delete_permanently;
                            cx.global_mut::<AppState>()
                                .settings
                                .confirm_delete_permanently = !cur;
                        },
                        cx,
                    ),
                    theme,
                ),
            ],
            theme,
        );

        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(general_section)
            .child(search_section)
    }

    fn render_quick_access(&self, theme: &PrefsTheme, cx: &mut Context<Self>) -> impl IntoElement {
        let s = cx.global::<AppState>().settings.clone();
        let quick_rows: Vec<AnyElement> = QuickAccessItem::ALL
            .into_iter()
            .filter(|item| cfg!(target_os = "macos") || *item != QuickAccessItem::Applications)
            .map(|item| {
                let visible = s.quick_access.is_visible(item);
                let id = match item {
                    QuickAccessItem::Recent => "pref-qa-recent",
                    QuickAccessItem::Starred => "pref-qa-starred",
                    QuickAccessItem::Home => "pref-qa-home",
                    QuickAccessItem::Applications => "pref-qa-apps",
                    QuickAccessItem::Desktop => "pref-qa-desktop",
                    QuickAccessItem::Documents => "pref-qa-documents",
                    QuickAccessItem::Downloads => "pref-qa-downloads",
                    QuickAccessItem::Pictures => "pref-qa-pictures",
                    QuickAccessItem::Music => "pref-qa-music",
                    QuickAccessItem::Videos => "pref-qa-videos",
                    QuickAccessItem::Trash => "pref-qa-trash",
                };
                Self::render_row(
                    tr(item.label_key()),
                    None,
                    Self::render_switch(
                        id,
                        visible,
                        theme,
                        move |cx| {
                            let cur = cx
                                .global::<AppState>()
                                .settings
                                .quick_access
                                .is_visible(item);
                            cx.global_mut::<AppState>()
                                .settings
                                .quick_access
                                .set_visible(item, !cur);
                        },
                        cx,
                    ),
                    theme,
                )
            })
            .collect();

        div().flex().flex_col().gap_5().child(Self::render_section(
            tr("Quick Access"),
            quick_rows,
            theme,
        ))
    }

    fn render_shortcuts(&self, theme: &PrefsTheme) -> impl IntoElement {
        let kbd_bg = theme.text.opacity(0.10);
        let is_mac = cfg!(target_os = "macos");
        let sections: &[(&str, &[(&str, &str)])] = &[
            (
                tr("General"),
                &[
                    (tr("New Tab"), if is_mac { "⌘T" } else { "Ctrl+T" }),
                    (tr("New Window"), if is_mac { "⌘N" } else { "Ctrl+N" }),
                    (tr("Close Tab"), if is_mac { "⌘W" } else { "Ctrl+W" }),
                    (tr("Toggle Sidebar"), "F9"),
                    (tr("Main Menu"), "F10"),
                    (tr("Full Screen"), if is_mac { "⌃⌘F / F11" } else { "F11" }),
                    (tr("Preferences"), if is_mac { "⌘," } else { "Ctrl+," }),
                    (
                        tr("Keyboard Shortcuts"),
                        if is_mac { "⌘/" } else { "Ctrl+?" },
                    ),
                    (tr("Help"), "F1"),
                    (tr("Quit"), if is_mac { "⌘Q" } else { "Ctrl+Q" }),
                ],
            ),
            (
                tr("Navigation"),
                &[
                    (tr("Go Back"), if is_mac { "⌘[" } else { "Alt+←" }),
                    (tr("Go Forward"), if is_mac { "⌘]" } else { "Alt+→" }),
                    (tr("Parent Folder"), if is_mac { "⌘↑" } else { "Alt+↑" }),
                    (tr("Home"), if is_mac { "⌘⇧H" } else { "Alt+Home" }),
                    (tr("Enter Location"), if is_mac { "⌘L" } else { "Ctrl+L" }),
                    (tr("Search"), if is_mac { "⌘F" } else { "Ctrl+F" }),
                    (tr("Reload"), if is_mac { "⌘R / F5" } else { "Ctrl+R / F5" }),
                ],
            ),
            (
                tr("View"),
                &[
                    (tr("Grid View"), if is_mac { "⌘1" } else { "Ctrl+1" }),
                    (tr("List View"), if is_mac { "⌘2" } else { "Ctrl+2" }),
                    (
                        tr("Show Hidden Files"),
                        if is_mac { "⌘H" } else { "Ctrl+H" },
                    ),
                    (
                        tr("Zoom In"),
                        if is_mac {
                            "⌘+ / ⌘="
                        } else {
                            "Ctrl++ / Ctrl+="
                        },
                    ),
                    (tr("Zoom Out"), if is_mac { "⌘-" } else { "Ctrl+-" }),
                    (tr("Reset Zoom"), if is_mac { "⌘0" } else { "Ctrl+0" }),
                ],
            ),
            (
                tr("Tabs"),
                &[
                    (
                        tr("Previous Tab"),
                        if is_mac {
                            "⌘⇧[ / Ctrl+Shift+Tab / Ctrl+PageUp"
                        } else {
                            "Ctrl+Shift+Tab / Ctrl+PageUp"
                        },
                    ),
                    (
                        tr("Next Tab"),
                        if is_mac {
                            "⌘⇧] / Ctrl+Tab / Ctrl+PageDown"
                        } else {
                            "Ctrl+Tab / Ctrl+PageDown"
                        },
                    ),
                ],
            ),
            (
                tr("Editing"),
                &[
                    (tr("Undo"), if is_mac { "⌘Z" } else { "Ctrl+Z" }),
                    (
                        tr("Redo"),
                        if is_mac {
                            "⇧⌘Z"
                        } else {
                            "Ctrl+Shift+Z / Ctrl+Y"
                        },
                    ),
                    (
                        tr("New Folder"),
                        if is_mac { "⌘⇧N" } else { "Ctrl+Shift+N" },
                    ),
                    (tr("Rename"), "F2"),
                    (tr("Copy"), if is_mac { "⌘C" } else { "Ctrl+C" }),
                    (tr("Cut"), if is_mac { "⌘X" } else { "Ctrl+X" }),
                    (tr("Paste"), if is_mac { "⌘V" } else { "Ctrl+V" }),
                    (tr("Duplicate"), if is_mac { "⌘D" } else { "Ctrl+D" }),
                    (tr("Select All"), if is_mac { "⌘A" } else { "Ctrl+A" }),
                    (tr("Move to Trash"), if is_mac { "⌘⌫" } else { "Delete" }),
                    (tr("Delete Permanently"), "Shift+Delete"),
                    (
                        tr("Properties"),
                        if is_mac { "⌘I" } else { "Ctrl+I / Alt+Enter" },
                    ),
                ],
            ),
        ];

        div()
            .flex()
            .flex_col()
            .gap_5()
            .children(sections.iter().map(|(section_title, rows)| {
                let rows_el = rows
                    .iter()
                    .map(|(label, accel)| {
                        div()
                            .w_full()
                            .px_4()
                            .py_2p5()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_sm()
                                    .text_color(theme.text)
                                    .child(*label),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .px_2()
                                    .py_0p5()
                                    .rounded_sm()
                                    .bg(kbd_bg)
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(*accel),
                            )
                            .into_any_element()
                    })
                    .collect();
                Self::render_section(section_title, rows_el, theme)
            }))
    }

    fn render_tech_rows(&self, theme: &PrefsTheme) -> Vec<AnyElement> {
        let link_row =
            |id: &'static str, title: &'static str, desc: &'static str, url: &'static str| {
                div()
                    .id(id)
                    .w_full()
                    .px_4()
                    .py_3()
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.hover_bg))
                    .on_click(move |_, _, _| {
                        let _ = open::that_detached(url);
                    })
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text)
                                    .child(title),
                            )
                            .child(div().text_xs().text_color(theme.text_muted).child(desc))
                            .child(div().text_xs().text_color(theme.accent).child(url)),
                    )
                    .child(
                        svg()
                            .path("icons/open-link.svg")
                            .size(sp(15.0))
                            .flex_shrink_0()
                            .text_color(theme.text_muted),
                    )
                    .into_any_element()
            };

        vec![
            link_row(
                "help-rust",
                "Rust",
                tr(
                    "Memory-safe systems programming language powering file operations and native platform bindings.",
                ),
                RUST_URL,
            ),
            link_row(
                "help-gpui",
                "GPUI",
                tr("Hardware-accelerated GPU UI framework used to render the entire interface."),
                GPUI_URL,
            ),
        ]
    }

    fn render_help(&self, _theme: &PrefsTheme) -> impl IntoElement {
        div().flex().flex_col().gap_5()
    }

    fn render_about(&self, theme: &PrefsTheme) -> impl IntoElement {
        let repo_pill = |id: &'static str, label: &'static str, url: &'static str| {
            div()
                .id(id)
                .px_3()
                .py_1()
                .rounded_md()
                .bg(theme.text.opacity(0.08))
                .hover(|s| s.bg(theme.text.opacity(0.14)))
                .cursor_pointer()
                .text_xs()
                .text_color(theme.accent)
                .flex()
                .items_center()
                .gap_1p5()
                .child(label)
                .child(
                    svg()
                        .path("icons/open-link.svg")
                        .size(sp(12.0))
                        .text_color(theme.accent),
                )
                .on_click(move |_, _, _| {
                    let _ = open::that_detached(url);
                })
        };

        let about_card = div()
            .w_full()
            .p_6()
            .flex()
            .flex_col()
            .items_center()
            .gap_2p5()
            .child(img("icons/app.svg").size(sp(64.0)))
            .child(
                div()
                    .text_xl()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text)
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
                    .text_color(theme.text_muted)
                    .text_center()
                    .child(tr("Access and organize files")),
            )
            .child(
                div()
                    .mt_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_wrap()
                    .gap_2()
                    .child(repo_pill(
                        "prefs-about-repo",
                        "github.com/carlosxfelipe/files",
                        HELP_REPO_URL,
                    ))
                    .child(repo_pill(
                        "prefs-about-upstream",
                        "gitlab.gnome.org/GNOME/nautilus",
                        "https://gitlab.gnome.org/GNOME/nautilus",
                    )),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_muted)
                    .text_center()
                    .child("Inspired by GNOME Files (Nautilus 51) · GPL-3.0-or-later"),
            )
            .into_any_element();

        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(Self::render_section(tr("General"), vec![about_card], theme))
            .child(Self::render_section(
                tr("Technologies"),
                self.render_tech_rows(theme),
                theme,
            ))
    }
}

impl Drop for PreferencesWindow {
    fn drop(&mut self) {
        PREFS_WINDOW.with(|c| *c.borrow_mut() = None);
    }
}

impl Focusable for PreferencesWindow {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for PreferencesWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let adwaita = cx.global::<AppState>().theme_for(window.appearance());
        let theme = PrefsTheme::from_adwaita(&adwaita);
        let nav_items = [
            (
                PrefsTab::Appearance,
                "icons/prefs-appearance.svg",
                tr("Appearance"),
            ),
            (PrefsTab::General, "icons/settings.svg", tr("General")),
            (
                PrefsTab::QuickAccess,
                "icons/quick-access.svg",
                tr("Quick Access"),
            ),
            (
                PrefsTab::Shortcuts,
                "icons/shortcuts.svg",
                tr("Keyboard Shortcuts"),
            ),
            (PrefsTab::Help, "icons/help.svg", tr("Help")),
            (PrefsTab::About, "icons/info.svg", tr("About")),
        ];

        let title = match self.active_tab {
            PrefsTab::Appearance => tr("Appearance"),
            PrefsTab::General => tr("General"),
            PrefsTab::QuickAccess => tr("Quick Access"),
            PrefsTab::Shortcuts => tr("Keyboard Shortcuts"),
            PrefsTab::Help => tr("Help"),
            PrefsTab::About => tr("About"),
        };

        let is_fullscreen = window.is_fullscreen();
        let is_client_decorated = matches!(window.window_decorations(), Decorations::Client { .. });
        let client_tiling = client_tiling(window);
        let corners = client_corner_radii(window);
        sync_linux_client_corners(window, corners);

        let button_layout = if is_client_decorated && !is_fullscreen {
            cx.button_layout()
        } else {
            None
        };
        let left_win_buttons = button_layout
            .as_ref()
            .map(|l| render_window_control_buttons(&l.left, theme.text, theme.hover_bg, window))
            .unwrap_or_default();
        let right_win_buttons = button_layout
            .as_ref()
            .map(|l| render_window_control_buttons(&l.right, theme.text, theme.hover_bg, window))
            .unwrap_or_default();

        let mut root = div()
            .id("preferences-window")
            .size_full()
            .relative()
            .overflow_hidden()
            .flex()
            .text_color(theme.text)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down));

        if let Some(tiling) = client_tiling {
            root = apply_csd_border_and_radii(root, tiling, corners, theme.border);
        }

        let has_left_btns = !left_win_buttons.is_empty();
        let sidebar_bg = crate::theme::effective_sidebar_bg(theme.sidebar_bg, is_fullscreen);

        root.child(
            div()
                .w(sp(216.0))
                .flex_shrink_0()
                .h_full()
                .bg(sidebar_bg)
                .rounded_tl(corners.top_left)
                .rounded_bl(corners.bottom_left)
                .border_r_1()
                .border_color(theme.border)
                .flex()
                .flex_col()
                .when(cfg!(target_os = "macos"), |d| {
                    d.child(div().h(px(44.0)).w_full())
                })
                .when(!cfg!(target_os = "macos"), |d| {
                    d.child(
                        div()
                            .h(if has_left_btns { sp(44.0) } else { sp(12.0) })
                            .relative()
                            .px_3()
                            .flex()
                            .items_center()
                            .when(is_client_decorated, |d| {
                                d.child(render_csd_drag_layer("prefs-sidebar-drag-bg"))
                            })
                            .when(has_left_btns, |d| {
                                d.child(
                                    div()
                                        .relative()
                                        .flex()
                                        .items_center()
                                        .gap_0p5()
                                        .children(left_win_buttons),
                                )
                            }),
                    )
                })
                .child(
                    div()
                        .mt_1()
                        .mb_1()
                        .px_4()
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted)
                        .child(tr("Preferences")),
                )
                .child(
                    div()
                        .id("prefs-sidebar-scroll")
                        .flex_1()
                        .overflow_y_scroll()
                        .pb_3()
                        .flex()
                        .flex_col()
                        .gap(sp(2.0))
                        .children(nav_items.into_iter().map(|(tab, icon, label)| {
                            let active = self.active_tab == tab;
                            let icon_color = if active {
                                theme.text
                            } else {
                                theme.text.opacity(0.82)
                            };
                            div()
                                .id(("prefs-nav", tab as usize))
                                .mx_2()
                                .px_2p5()
                                .py(sp(6.0))
                                .rounded_md()
                                .border_1()
                                .border_color(gpui::transparent_black())
                                .cursor_pointer()
                                .flex()
                                .items_center()
                                .gap_2p5()
                                .bg(if active {
                                    theme.active_bg
                                } else {
                                    gpui::transparent_black()
                                })
                                .hover(|s| {
                                    s.bg(if active {
                                        theme.active_bg
                                    } else {
                                        theme.hover_bg
                                    })
                                })
                                .child(
                                    svg()
                                        .path(icon)
                                        .size(sp(15.0))
                                        .flex_shrink_0()
                                        .text_color(icon_color),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(if active {
                                            gpui::FontWeight::SEMIBOLD
                                        } else {
                                            gpui::FontWeight::NORMAL
                                        })
                                        .text_color(if active {
                                            theme.text
                                        } else {
                                            theme.text.opacity(0.88)
                                        })
                                        .truncate()
                                        .child(label),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.active_tab = tab;
                                    cx.notify();
                                }))
                        })),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .bg(theme.content_bg)
                .rounded_tr(corners.top_right)
                .rounded_br(corners.bottom_right)
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(if cfg!(target_os = "macos") {
                            Length::from(px(46.0))
                        } else {
                            Length::from(sp(46.0))
                        })
                        .relative()
                        .pl_6()
                        .pr_3()
                        .flex()
                        .items_center()
                        .justify_between()
                        .border_b_1()
                        .border_color(theme.border)
                        .when(is_client_decorated, |d| {
                            d.child(render_csd_drag_layer("prefs-content-drag-bg"))
                        })
                        .child(
                            div()
                                .relative()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_base()
                                .child(title),
                        )
                        .when(!right_win_buttons.is_empty(), |d| {
                            d.child(
                                div()
                                    .relative()
                                    .flex()
                                    .items_center()
                                    .gap_0p5()
                                    .children(right_win_buttons),
                            )
                        }),
                )
                .child(
                    div()
                        .id("prefs-content-scroll")
                        .flex_1()
                        .min_w_0()
                        .overflow_y_scroll()
                        .p_5()
                        .child(match self.active_tab {
                            PrefsTab::Appearance => {
                                self.render_appearance(&theme, cx).into_any_element()
                            }
                            PrefsTab::General => self.render_general(&theme, cx).into_any_element(),
                            PrefsTab::QuickAccess => {
                                self.render_quick_access(&theme, cx).into_any_element()
                            }
                            PrefsTab::Shortcuts => self.render_shortcuts(&theme).into_any_element(),
                            PrefsTab::Help => self.render_help(&theme).into_any_element(),
                            PrefsTab::About => self.render_about(&theme).into_any_element(),
                        }),
                ),
        )
        .when_some(client_tiling, |d, tiling| {
            d.children(render_resize_handles(tiling))
        })
    }
}

fn open_preferences_with_tab(tab: PrefsTab, switch_if_open: bool, cx: &mut App) {
    let existing = PREFS_WINDOW.with(|c| c.borrow().clone());
    if let Some(handle) = existing
        && handle
            .update(cx, |win, window, cx| {
                if switch_if_open {
                    win.set_tab(tab, cx);
                }
                activate_and_deminiaturize(window);
            })
            .is_ok()
    {
        return;
    }

    let bounds = Bounds::centered(None, size(px(1020.0), px(650.0)), cx);
    let task = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(980.0), px(520.0))),
            kind: WindowKind::Normal,
            #[cfg(target_os = "macos")]
            titlebar: Some(gpui::TitlebarOptions {
                title: None,
                appears_transparent: true,
                traffic_light_position: Some(gpui::point(px(16.0), px(16.0))),
            }),
            #[cfg(target_os = "macos")]
            window_background: gpui::WindowBackgroundAppearance::Blurred,
            #[cfg(not(target_os = "macos"))]
            window_decorations: Some(gpui::WindowDecorations::Client),
            #[cfg(not(target_os = "macos"))]
            window_background: gpui::WindowBackgroundAppearance::Transparent,
            ..base_window_options()
        },
        move |window, cx| {
            window.set_window_title(tr("Preferences"));
            apply_window_text_scale(window, cx);
            cx.new(|cx| PreferencesWindow::new(tab, window, cx))
        },
    );
    cx.spawn(async move |cx| {
        if let Ok(handle) = task.await {
            let _ = cx.update(|_| {
                PREFS_WINDOW.with(|c| *c.borrow_mut() = Some(handle));
            });
        }
    })
    .detach();
}

pub fn open_native_preferences_window(cx: &mut App) {
    open_preferences_with_tab(PrefsTab::Appearance, false, cx);
}

pub fn open_shortcuts_in_preferences(cx: &mut App) {
    open_preferences_with_tab(PrefsTab::Shortcuts, true, cx);
}

pub fn open_help_in_preferences(cx: &mut App) {
    open_preferences_with_tab(PrefsTab::Help, true, cx);
}

pub fn open_about_in_preferences(cx: &mut App) {
    open_preferences_with_tab(PrefsTab::About, true, cx);
}

pub fn sync_preferences_window(cx: &mut App) {
    let existing = PREFS_WINDOW.with(|c| c.borrow().clone());
    if let Some(handle) = existing {
        if handle.update(cx, |_, _, cx| cx.notify()).is_err() {
            PREFS_WINDOW.with(|c| *c.borrow_mut() = None);
        }
    }
}
