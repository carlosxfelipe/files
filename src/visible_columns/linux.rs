use std::cell::RefCell;
use std::path::PathBuf;

use gpui::{
    AnyElement, App, Bounds, Context, FocusHandle, Focusable, KeyDownEvent, Window, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div, prelude::*, px, size,
};

use crate::app_state::{
    AppState, activate_and_deminiaturize, base_window_options, is_secondary_modifier,
    notify_all_windows_settings, sp,
};
use crate::config::{ListColumnConfig, Settings};
use crate::i18n::tr;

thread_local! {
    static VC_WINDOW: RefCell<Option<WindowHandle<VisibleColumnsWindow>>> = const { RefCell::new(None) };
}

fn mutate_columns<F: FnOnce(&mut Vec<ListColumnConfig>)>(
    dir: Option<&PathBuf>,
    settings: &mut Settings,
    f: F,
) {
    if let Some(d) = dir
        && let Some(custom) = settings.folder_list_columns.get_mut(d)
    {
        f(custom);
    } else {
        f(&mut settings.list_columns);
    }
}

struct VisibleColumnsWindow {
    focus_handle: FocusHandle,
    current_dir: Option<PathBuf>,
    subtitle: String,
}

impl VisibleColumnsWindow {
    fn new(
        current_dir: Option<PathBuf>,
        subtitle: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        Self {
            focus_handle,
            current_dir,
            subtitle,
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, _cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        if ks.key == "escape" || (is_secondary_modifier(&ks.modifiers) && ks.key == "w") {
            window.remove_window();
        }
    }
}

impl Drop for VisibleColumnsWindow {
    fn drop(&mut self) {
        VC_WINDOW.with(|c| *c.borrow_mut() = None);
    }
}

impl Focusable for VisibleColumnsWindow {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for VisibleColumnsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppState>().theme_for(window.appearance());
        let settings = cx.global::<AppState>().settings.clone();
        let columns: Vec<ListColumnConfig> = settings
            .columns_for_dir(self.current_dir.as_deref())
            .to_vec();
        let col_count = columns.len();
        let is_folder_custom = self
            .current_dir
            .as_ref()
            .is_some_and(|d| settings.folder_list_columns.contains_key(d));

        let mut rows: Vec<AnyElement> = Vec::new();
        rows.push(
            div()
                .w_full()
                .px_3p5()
                .py_2p5()
                .pl(sp(62.0))
                .text_sm()
                .text_color(theme.text)
                .child(tr("Name"))
                .into_any_element(),
        );

        for (idx, col_cfg) in columns.iter().enumerate() {
            rows.push(
                div()
                    .w_full()
                    .h(px(1.0))
                    .bg(theme.subtle_border)
                    .into_any_element(),
            );
            let can_up = idx > 0;
            let can_down = idx + 1 < col_count;
            let visible = col_cfg.visible;

            let arrow_btn = |id: (&'static str, usize), glyph: &'static str, enabled: bool| {
                div()
                    .id(id)
                    .size(sp(22.0))
                    .rounded_md()
                    .bg(theme.window_bg)
                    .border_1()
                    .border_color(theme.subtle_border)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_xs()
                    .text_color(if enabled {
                        theme.text
                    } else {
                        theme.text_muted.opacity(0.4)
                    })
                    .when(enabled, |d| {
                        d.cursor_pointer().hover(|s| s.bg(theme.hover_bg))
                    })
                    .child(glyph)
            };

            let up_btn = arrow_btn(("vc-up", idx), "↑", can_up).when(can_up, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| {
                    let dir = this.current_dir.clone();
                    mutate_columns(
                        dir.as_ref(),
                        &mut cx.global_mut::<AppState>().settings,
                        |cols| {
                            if idx > 0 && idx < cols.len() {
                                cols.swap(idx, idx - 1);
                            }
                        },
                    );
                    notify_all_windows_settings(cx);
                    cx.notify();
                }))
            });

            let down_btn = arrow_btn(("vc-down", idx), "↓", can_down).when(can_down, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| {
                    let dir = this.current_dir.clone();
                    mutate_columns(
                        dir.as_ref(),
                        &mut cx.global_mut::<AppState>().settings,
                        |cols| {
                            if idx + 1 < cols.len() {
                                cols.swap(idx, idx + 1);
                            }
                        },
                    );
                    notify_all_windows_settings(cx);
                    cx.notify();
                }))
            });

            let switch = div()
                .id(("vc-toggle", idx))
                .w(sp(36.0))
                .h(sp(20.0))
                .p(sp(2.0))
                .rounded_full()
                .bg(if visible { theme.accent } else { theme.border })
                .cursor_pointer()
                .flex()
                .items_center()
                .when(visible, |d| d.justify_end())
                .when(!visible, |d| d.justify_start())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let dir = this.current_dir.clone();
                    mutate_columns(
                        dir.as_ref(),
                        &mut cx.global_mut::<AppState>().settings,
                        |cols| {
                            if let Some(c) = cols.get_mut(idx) {
                                c.visible = !c.visible;
                            }
                        },
                    );
                    notify_all_windows_settings(cx);
                    cx.notify();
                }))
                .child(div().size(sp(16.0)).rounded_full().bg(gpui::white()));

            rows.push(
                div()
                    .w_full()
                    .px_3()
                    .py_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(up_btn)
                    .child(down_btn)
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .text_color(theme.text)
                            .child(tr(col_cfg.column.label_key())),
                    )
                    .child(switch)
                    .into_any_element(),
            );
        }

        let scope_card = self.current_dir.is_some().then(|| {
            div()
                .w_full()
                .px_3p5()
                .py_2p5()
                .rounded_xl()
                .bg(theme.card_bg)
                .border_1()
                .border_color(theme.subtle_border)
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.text)
                        .child(tr("Only Apply to Current Folder")),
                )
                .child(
                    div()
                        .id("vc-folder-only")
                        .w(sp(36.0))
                        .h(sp(20.0))
                        .p(sp(2.0))
                        .rounded_full()
                        .bg(if is_folder_custom {
                            theme.accent
                        } else {
                            theme.border
                        })
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .when(is_folder_custom, |d| d.justify_end())
                        .when(!is_folder_custom, |d| d.justify_start())
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(d) = this.current_dir.clone() {
                                let settings = &mut cx.global_mut::<AppState>().settings;
                                if settings.folder_list_columns.contains_key(&d) {
                                    settings.folder_list_columns.remove(&d);
                                } else {
                                    let seed = settings.list_columns.clone();
                                    settings.folder_list_columns.insert(d, seed);
                                }
                                notify_all_windows_settings(cx);
                                cx.notify();
                            }
                        }))
                        .child(div().size(sp(16.0)).rounded_full().bg(gpui::white())),
                )
        });

        div()
            .id("vc-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .bg(theme.window_bg)
            .text_color(theme.text)
            .overflow_y_scroll()
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .when(!self.subtitle.is_empty(), |d| {
                d.child(
                    div()
                        .px_1()
                        .text_xs()
                        .text_color(theme.text_secondary)
                        .child(self.subtitle.clone()),
                )
            })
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
                    .children(rows),
            )
            .children(scope_card)
    }
}

pub fn open_native_visible_columns_window(
    current_dir: Option<PathBuf>,
    subtitle: String,
    cx: &mut App,
) {
    let existing = VC_WINDOW.with(|c| c.borrow().clone());
    if let Some(handle) = existing
        && handle
            .update(cx, |win, window, cx| {
                win.current_dir = current_dir.clone();
                win.subtitle = subtitle.clone();
                activate_and_deminiaturize(window);
                cx.notify();
            })
            .is_ok()
    {
        return;
    }

    let bounds = Bounds::centered(None, size(px(420.0), px(500.0)), cx);
    let task = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(360.0), px(400.0))),
            kind: WindowKind::Normal,
            ..base_window_options()
        },
        move |window, cx| {
            window.set_window_title(tr("Visible Columns"));
            crate::app_state::apply_window_text_scale(window, cx);
            cx.new(|cx| VisibleColumnsWindow::new(current_dir, subtitle, window, cx))
        },
    );
    cx.spawn(async move |cx| {
        if let Ok(handle) = task.await {
            let _ = cx.update(|_| {
                VC_WINDOW.with(|c| *c.borrow_mut() = Some(handle));
            });
        }
    })
    .detach();
}

pub fn sync_visible_columns_window(cx: &mut App) {
    let existing = VC_WINDOW.with(|c| c.borrow().clone());
    if let Some(handle) = existing {
        if handle.update(cx, |_, _, cx| cx.notify()).is_err() {
            VC_WINDOW.with(|c| *c.borrow_mut() = None);
        }
    }
}
