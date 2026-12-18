use gpui::{
    Context, FocusHandle, Focusable, KeyDownEvent, MouseButton, Window, div, prelude::*, px, svg,
};

use crate::app_state::{AppState, notify_all_windows_settings};
use crate::config::{ClickPolicy, ColorScheme, DateFormat, SortBy, ViewKind};
use crate::i18n::tr;
use crate::theme::AdwaitaTheme;

pub struct PreferencesWindow {
    focus_handle: FocusHandle,
}

impl PreferencesWindow {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        cx.observe_window_appearance(window, |_, _, cx| cx.notify())
            .detach();
        Self { focus_handle }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, _cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            window.remove_window();
        }
    }
}

impl Focusable for PreferencesWindow {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

fn render_toggle(
    id: &'static str,
    checked: bool,
    theme: &AdwaitaTheme,
    on_click: impl Fn(&mut PreferencesWindow, &mut Window, &mut Context<PreferencesWindow>) + 'static,
    cx: &mut Context<PreferencesWindow>,
) -> impl IntoElement {
    let track_bg = if checked {
        theme.accent
    } else {
        theme.text.opacity(0.22)
    };
    div()
        .id(id)
        .cursor_pointer()
        .w(px(40.0))
        .h(px(22.0))
        .rounded_full()
        .bg(track_bg)
        .p(px(2.0))
        .flex()
        .items_center()
        .when(checked, |d| d.justify_end())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx)))
        .child(
            div()
                .size(px(18.0))
                .rounded_full()
                .bg(gpui::white())
                .shadow_sm(),
        )
}

fn render_segmented<T: Copy + PartialEq + 'static>(
    id_prefix: &'static str,
    options: &[(T, &'static str)],
    current: T,
    theme: &AdwaitaTheme,
    on_pick: impl Fn(T, &mut AppState) + Copy + 'static,
    cx: &mut Context<PreferencesWindow>,
) -> impl IntoElement {
    div()
        .rounded_md()
        .bg(theme.text.opacity(0.07))
        .p(px(2.0))
        .flex()
        .items_center()
        .gap(px(2.0))
        .children(options.iter().enumerate().map(|(i, &(val, label))| {
            let active = val == current;
            div()
                .id((id_prefix, i))
                .cursor_pointer()
                .px_2p5()
                .py(px(4.0))
                .rounded(px(5.0))
                .text_xs()
                .font_weight(if active {
                    gpui::FontWeight::SEMIBOLD
                } else {
                    gpui::FontWeight::NORMAL
                })
                .bg(if active {
                    theme.elevated_bg
                } else {
                    gpui::transparent_black()
                })
                .text_color(if active {
                    theme.text
                } else {
                    theme.text_secondary
                })
                .when(active, |d| d.shadow_sm())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |_, _, _, cx| {
                    on_pick(val, cx.global_mut::<AppState>());
                    notify_all_windows_settings(cx);
                }))
                .child(label)
        }))
}

impl Render for PreferencesWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = cx.global::<AppState>().settings.clone();
        let theme = cx.global::<AppState>().theme_for(window.appearance());

        let section = |title: &'static str, content: gpui::Div| {
            div()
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
                    content
                        .rounded_lg()
                        .bg(theme.card_bg)
                        .border_1()
                        .border_color(theme.border)
                        .flex()
                        .flex_col(),
                )
        };

        let row = |title: &'static str,
                   subtitle: Option<&'static str>,
                   control: gpui::AnyElement,
                   first: bool| {
            let mut d = div()
                .px_3p5()
                .py_2p5()
                .flex()
                .items_center()
                .justify_between()
                .gap_3();
            if !first {
                d = d.border_t_1().border_color(theme.subtle_border);
            }
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(div().text_sm().child(title))
                    .when_some(subtitle, |d, sub| {
                        d.child(div().text_xs().text_color(theme.text_muted).child(sub))
                    }),
            )
            .child(control)
        };

        div()
            .id("prefs-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .bg(theme.window_bg)
            .text_color(theme.text)
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(46.0))
                    .px_4()
                    .border_b_1()
                    .border_color(theme.border)
                    .bg(theme.headerbar_bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(
                        svg()
                            .path("icons/menu.svg")
                            .size(px(14.0))
                            .text_color(theme.text_secondary),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(tr("Preferences")),
                    ),
            )
            .child(
                div()
                    .id("prefs-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .p_5()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(section(
                        tr("Appearance"),
                        div()
                            .child(row(
                                tr("Style"),
                                None,
                                render_segmented(
                                    "pref-scheme",
                                    &[
                                        (ColorScheme::System, tr("System")),
                                        (ColorScheme::Light, tr("Light")),
                                        (ColorScheme::Dark, tr("Dark")),
                                    ],
                                    settings.color_scheme,
                                    &theme,
                                    |val, st| st.settings.color_scheme = val,
                                    cx,
                                )
                                .into_any_element(),
                                true,
                            ))
                            .child(row(
                                tr("Default View"),
                                None,
                                render_segmented(
                                    "pref-view",
                                    &[
                                        (ViewKind::Grid, tr("Grid")),
                                        (ViewKind::List, tr("List")),
                                    ],
                                    settings.default_view,
                                    &theme,
                                    |val, st| st.settings.default_view = val,
                                    cx,
                                )
                                .into_any_element(),
                                false,
                            ))
                            .child(row(
                                tr("Show Thumbnails"),
                                Some(tr("Preview image files directly in Grid View")),
                                render_toggle(
                                    "pref-thumbs",
                                    settings.show_image_thumbnails,
                                    &theme,
                                    |_, _, cx| {
                                        let s = &mut cx.global_mut::<AppState>().settings;
                                        s.show_image_thumbnails = !s.show_image_thumbnails;
                                        notify_all_windows_settings(cx);
                                    },
                                    cx,
                                )
                                .into_any_element(),
                                false,
                            )),
                    ))
                    .child(section(
                        tr("General"),
                        div()
                            .child(row(
                                tr("Sort Folders Before Files"),
                                None,
                                render_toggle(
                                    "pref-folders-first",
                                    settings.folders_first,
                                    &theme,
                                    |_, _, cx| {
                                        let s = &mut cx.global_mut::<AppState>().settings;
                                        s.folders_first = !s.folders_first;
                                        notify_all_windows_settings(cx);
                                    },
                                    cx,
                                )
                                .into_any_element(),
                                true,
                            ))
                            .child(row(
                                tr("Show Hidden Files"),
                                None,
                                render_toggle(
                                    "pref-hidden",
                                    settings.show_hidden,
                                    &theme,
                                    |_, _, cx| {
                                        let s = &mut cx.global_mut::<AppState>().settings;
                                        s.show_hidden = !s.show_hidden;
                                        notify_all_windows_settings(cx);
                                    },
                                    cx,
                                )
                                .into_any_element(),
                                false,
                            ))
                            .child(row(
                                tr("Default Sort Order"),
                                None,
                                render_segmented(
                                    "pref-sort",
                                    &[
                                        (SortBy::Name, tr("Name")),
                                        (SortBy::Size, tr("Size")),
                                        (SortBy::Type, tr("Type")),
                                        (SortBy::Modified, tr("Modified")),
                                    ],
                                    settings.sort_by,
                                    &theme,
                                    |val, st| st.settings.sort_by = val,
                                    cx,
                                )
                                .into_any_element(),
                                false,
                            ))
                            .child(row(
                                tr("Action to Open Items"),
                                None,
                                render_segmented(
                                    "pref-click",
                                    &[
                                        (ClickPolicy::Single, tr("Single Click")),
                                        (ClickPolicy::Double, tr("Double Click")),
                                    ],
                                    settings.click_policy,
                                    &theme,
                                    |val, st| st.settings.click_policy = val,
                                    cx,
                                )
                                .into_any_element(),
                                false,
                            ))
                            .child(row(
                                tr("Date and Time Format"),
                                None,
                                render_segmented(
                                    "pref-date",
                                    &[
                                        (DateFormat::Simple, tr("Simple")),
                                        (DateFormat::Detailed, tr("Detailed")),
                                    ],
                                    settings.date_format,
                                    &theme,
                                    |val, st| st.settings.date_format = val,
                                    cx,
                                )
                                .into_any_element(),
                                false,
                            )),
                    ))
                    .child(section(
                        tr("Search and Behavior"),
                        div()
                            .child(row(
                                tr("Search in Subfolders"),
                                None,
                                render_toggle(
                                    "pref-recursive",
                                    settings.recursive_search,
                                    &theme,
                                    |_, _, cx| {
                                        let s = &mut cx.global_mut::<AppState>().settings;
                                        s.recursive_search = !s.recursive_search;
                                        notify_all_windows_settings(cx);
                                    },
                                    cx,
                                )
                                .into_any_element(),
                                true,
                            ))
                            .child(row(
                                tr("Always Use Location Entry"),
                                Some(tr("Show editable path bar instead of breadcrumb buttons")),
                                render_toggle(
                                    "pref-location-entry",
                                    settings.always_use_location_entry,
                                    &theme,
                                    |_, _, cx| {
                                        let s = &mut cx.global_mut::<AppState>().settings;
                                        s.always_use_location_entry =
                                            !s.always_use_location_entry;
                                        notify_all_windows_settings(cx);
                                    },
                                    cx,
                                )
                                .into_any_element(),
                                false,
                            ))
                            .child(row(
                                tr("Confirm Permanent Deletion"),
                                None,
                                render_toggle(
                                    "pref-confirm-del",
                                    settings.confirm_delete_permanently,
                                    &theme,
                                    |_, _, cx| {
                                        let s = &mut cx.global_mut::<AppState>().settings;
                                        s.confirm_delete_permanently =
                                            !s.confirm_delete_permanently;
                                        notify_all_windows_settings(cx);
                                    },
                                    cx,
                                )
                                .into_any_element(),
                                false,
                            )),
                    )),
            )
    }
}
