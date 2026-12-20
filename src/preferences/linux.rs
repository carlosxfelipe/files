use std::cell::RefCell;

use gpui::{
    AnyElement, App, Bounds, Context, FocusHandle, Focusable, KeyDownEvent, Window, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div, prelude::*, px, size,
};

use crate::app_state::{
    AppState, activate_and_deminiaturize, base_window_options, is_secondary_modifier,
    notify_all_windows_settings, sp,
};
use crate::config::{ClickPolicy, ColorScheme, DateFormat, QuickAccessItem, SortBy, ViewKind};
use crate::i18n::tr;
use crate::theme::AdwaitaTheme;

thread_local! {
    static PREFS_WINDOW: RefCell<Option<WindowHandle<PreferencesWindow>>> = const { RefCell::new(None) };
}

struct PreferencesWindow {
    focus_handle: FocusHandle,
}

impl PreferencesWindow {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        Self { focus_handle }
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
        theme: &AdwaitaTheme,
        on_toggle: impl Fn(&mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .id(id)
            .w(sp(38.0))
            .h(sp(22.0))
            .p(sp(2.0))
            .rounded_full()
            .bg(if checked { theme.accent } else { theme.border })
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
        theme: &AdwaitaTheme,
        on_select: impl Fn(T, &mut App) + Copy + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .p(sp(2.0))
            .rounded_lg()
            .bg(theme.window_bg)
            .border_1()
            .border_color(theme.subtle_border)
            .flex()
            .items_center()
            .gap_0p5()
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
                        gpui::transparent_black()
                    })
                    .text_color(if selected {
                        theme.accent_fg
                    } else {
                        theme.text
                    })
                    .cursor_pointer()
                    .when(!selected, |d| d.hover(|s| s.bg(theme.hover_bg)))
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
        theme: &AdwaitaTheme,
    ) -> AnyElement {
        div()
            .w_full()
            .px_3p5()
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
                    .gap_0p5()
                    .child(div().text_sm().text_color(theme.text).child(title))
                    .when_some(subtitle, |d, sub| {
                        d.child(div().text_xs().text_color(theme.text_secondary).child(sub))
                    }),
            )
            .child(control)
            .into_any_element()
    }

    fn render_section(
        title: &'static str,
        rows: Vec<AnyElement>,
        theme: &AdwaitaTheme,
    ) -> AnyElement {
        let mut card_children: Vec<AnyElement> = Vec::new();
        for (i, row) in rows.into_iter().enumerate() {
            if i > 0 {
                card_children.push(
                    div()
                        .w_full()
                        .h(px(1.0))
                        .bg(theme.subtle_border)
                        .into_any_element(),
                );
            }
            card_children.push(row);
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(
                div()
                    .px_1()
                    .text_xs()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_secondary)
                    .child(title),
            )
            .child(
                div()
                    .w_full()
                    .rounded_xl()
                    .bg(theme.card_bg)
                    .border_1()
                    .border_color(theme.subtle_border)
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .children(card_children),
            )
            .into_any_element()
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
        let theme = cx.global::<AppState>().theme_for(window.appearance());
        let s = cx.global::<AppState>().settings.clone();

        let appearance_section = Self::render_section(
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
                        &theme,
                        |v, cx| cx.global_mut::<AppState>().settings.color_scheme = v,
                        cx,
                    ),
                    &theme,
                ),
                Self::render_row(
                    tr("Default View"),
                    None,
                    Self::render_segmented(
                        "pref-view",
                        &[(tr("Grid"), ViewKind::Grid), (tr("List"), ViewKind::List)],
                        s.default_view,
                        &theme,
                        |v, cx| cx.global_mut::<AppState>().settings.default_view = v,
                        cx,
                    ),
                    &theme,
                ),
                Self::render_row(
                    tr("Show Thumbnails"),
                    Some(tr("Preview image files directly in Grid View")),
                    Self::render_switch(
                        "pref-thumbs",
                        s.show_image_thumbnails,
                        &theme,
                        |cx| {
                            let cur = cx.global::<AppState>().settings.show_image_thumbnails;
                            cx.global_mut::<AppState>().settings.show_image_thumbnails = !cur;
                        },
                        cx,
                    ),
                    &theme,
                ),
            ],
            &theme,
        );

        let general_section = Self::render_section(
            tr("General"),
            vec![
                Self::render_row(
                    tr("Sort Folders Before Files"),
                    None,
                    Self::render_switch(
                        "pref-folders-first",
                        s.folders_first,
                        &theme,
                        |cx| {
                            let cur = cx.global::<AppState>().settings.folders_first;
                            cx.global_mut::<AppState>().settings.folders_first = !cur;
                        },
                        cx,
                    ),
                    &theme,
                ),
                Self::render_row(
                    tr("Show Hidden Files"),
                    None,
                    Self::render_switch(
                        "pref-hidden",
                        s.show_hidden,
                        &theme,
                        |cx| {
                            let cur = cx.global::<AppState>().settings.show_hidden;
                            cx.global_mut::<AppState>().settings.show_hidden = !cur;
                        },
                        cx,
                    ),
                    &theme,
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
                        &theme,
                        |v, cx| cx.global_mut::<AppState>().settings.sort_by = v,
                        cx,
                    ),
                    &theme,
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
                        &theme,
                        |v, cx| cx.global_mut::<AppState>().settings.click_policy = v,
                        cx,
                    ),
                    &theme,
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
                        &theme,
                        |v, cx| cx.global_mut::<AppState>().settings.date_format = v,
                        cx,
                    ),
                    &theme,
                ),
            ],
            &theme,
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
                        &theme,
                        |cx| {
                            let cur = cx.global::<AppState>().settings.recursive_search;
                            cx.global_mut::<AppState>().settings.recursive_search = !cur;
                        },
                        cx,
                    ),
                    &theme,
                ),
                Self::render_row(
                    tr("Always Use Location Entry"),
                    Some(tr("Show editable path bar instead of breadcrumb buttons")),
                    Self::render_switch(
                        "pref-location-entry",
                        s.always_use_location_entry,
                        &theme,
                        |cx| {
                            let cur = cx.global::<AppState>().settings.always_use_location_entry;
                            cx.global_mut::<AppState>().settings.always_use_location_entry = !cur;
                        },
                        cx,
                    ),
                    &theme,
                ),
                Self::render_row(
                    tr("Confirm Permanent Deletion"),
                    None,
                    Self::render_switch(
                        "pref-confirm-del",
                        s.confirm_delete_permanently,
                        &theme,
                        |cx| {
                            let cur = cx.global::<AppState>().settings.confirm_delete_permanently;
                            cx.global_mut::<AppState>().settings.confirm_delete_permanently = !cur;
                        },
                        cx,
                    ),
                    &theme,
                ),
            ],
            &theme,
        );

        let quick_rows: Vec<AnyElement> = QuickAccessItem::ALL
            .into_iter()
            .filter(|item| *item != QuickAccessItem::Applications)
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
                        &theme,
                        move |cx| {
                            let cur = cx.global::<AppState>().settings.quick_access.is_visible(item);
                            cx.global_mut::<AppState>()
                                .settings
                                .quick_access
                                .set_visible(item, !cur);
                        },
                        cx,
                    ),
                    &theme,
                )
            })
            .collect();

        let quick_access_section = Self::render_section(tr("Quick Access"), quick_rows, &theme);

        div()
            .id("prefs-root")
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
            .child(appearance_section)
            .child(general_section)
            .child(search_section)
            .child(quick_access_section)
    }
}

pub fn open_native_preferences_window(cx: &mut App) {
    let existing = PREFS_WINDOW.with(|c| c.borrow().clone());
    if let Some(handle) = existing
        && handle
            .update(cx, |_, window, _| activate_and_deminiaturize(window))
            .is_ok()
    {
        return;
    }

    let bounds = Bounds::centered(None, size(px(580.0), px(640.0)), cx);
    let task = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(480.0), px(440.0))),
            kind: WindowKind::Normal,
            ..base_window_options()
        },
        |window, cx| {
            window.set_window_title(tr("Preferences"));
            crate::app_state::apply_window_text_scale(window, cx);
            cx.new(|cx| PreferencesWindow::new(window, cx))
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

pub fn sync_preferences_window(cx: &mut App) {
    let existing = PREFS_WINDOW.with(|c| c.borrow().clone());
    if let Some(handle) = existing {
        if handle.update(cx, |_, _, cx| cx.notify()).is_err() {
            PREFS_WINDOW.with(|c| *c.borrow_mut() = None);
        }
    }
}
