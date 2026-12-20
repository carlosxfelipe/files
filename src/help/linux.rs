use std::cell::RefCell;

use gpui::{
    App, Bounds, Context, FocusHandle, Focusable, KeyDownEvent, Window, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, div, prelude::*, px, size,
};

use crate::app_state::{
    AppState, activate_and_deminiaturize, base_window_options, is_secondary_modifier,
};
use crate::i18n::tr;

const RUST_URL: &str = "https://www.rust-lang.org/";
const GPUI_URL: &str = "https://www.gpui.rs/";

thread_local! {
    static HELP_WINDOW: RefCell<Option<WindowHandle<HelpWindow>>> = const { RefCell::new(None) };
}

struct HelpWindow {
    focus_handle: FocusHandle,
}

impl HelpWindow {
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
}

impl Drop for HelpWindow {
    fn drop(&mut self) {
        HELP_WINDOW.with(|c| *c.borrow_mut() = None);
    }
}

impl Focusable for HelpWindow {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for HelpWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppState>().theme_for(window.appearance());

        let link_card = |id: &'static str, title: &'static str, desc: &'static str, url: &'static str| {
            div()
                .id(id)
                .w_full()
                .p_3p5()
                .rounded_xl()
                .bg(theme.card_bg)
                .border_1()
                .border_color(theme.subtle_border)
                .cursor_pointer()
                .hover(|s| s.bg(theme.hover_bg))
                .on_click(move |_, _, _| {
                    let _ = open::that_detached(url);
                })
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(theme.text)
                                .child(title),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_secondary)
                                .child(desc),
                        )
                        .child(div().text_xs().text_color(theme.accent).child(url)),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.text_secondary)
                        .child("↗"),
                )
        };

        div()
            .id("help-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .bg(theme.window_bg)
            .text_color(theme.text)
            .p_5()
            .flex()
            .flex_col()
            .gap_3p5()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .text_base()
                            .font_weight(gpui::FontWeight::BOLD)
                            .child("Files (Rust + GPUI)"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child("Fork of GNOME Files built with Rust and GPUI."),
                    ),
            )
            .child(link_card(
                "help-rust",
                "Rust",
                "Memory-safe systems programming language powering file operations and native platform bindings.",
                RUST_URL,
            ))
            .child(link_card(
                "help-gpui",
                "GPUI",
                "Hardware-accelerated GPU UI framework used to render the entire interface.",
                GPUI_URL,
            ))
    }
}

pub fn open_native_help_window(cx: &mut App) {
    let existing = HELP_WINDOW.with(|c| c.borrow().clone());
    if let Some(handle) = existing
        && handle
            .update(cx, |_, window, _| activate_and_deminiaturize(window))
            .is_ok()
    {
        return;
    }

    let bounds = Bounds::centered(None, size(px(460.0), px(310.0)), cx);
    let task = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            kind: WindowKind::Normal,
            is_resizable: false,
            ..base_window_options()
        },
        |window, cx| {
            window.set_window_title(tr("Help"));
            crate::app_state::apply_window_text_scale(window, cx);
            cx.new(|cx| HelpWindow::new(window, cx))
        },
    );
    cx.spawn(async move |cx| {
        if let Ok(handle) = task.await {
            let _ = cx.update(|_| {
                HELP_WINDOW.with(|c| *c.borrow_mut() = Some(handle));
            });
        }
    })
    .detach();
}

pub fn sync_help_window_appearance(cx: &mut App) {
    let existing = HELP_WINDOW.with(|c| c.borrow().clone());
    if let Some(handle) = existing {
        if handle.update(cx, |_, _, cx| cx.notify()).is_err() {
            HELP_WINDOW.with(|c| *c.borrow_mut() = None);
        }
    }
}
