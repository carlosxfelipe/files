use std::cell::RefCell;

use gpui::{
    App, Bounds, Context, Entity, FocusHandle, Focusable, KeyDownEvent, Window, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div, prelude::*, px, size,
};

use crate::app_state::{AppState, base_window_options, is_secondary_modifier};
use crate::config::ColorScheme;
use crate::i18n::tr;
use crate::text_input::TextInput;

type ConfirmCallback = Box<dyn FnOnce(String, &mut App)>;

thread_local! {
    static INPUT_WIN: RefCell<Option<WindowHandle<InputDialogWindow>>> = const { RefCell::new(None) };
}

fn transform_case(raw: &str, mode: usize, preserve_ext: bool) -> String {
    let (stem, ext) = if preserve_ext {
        if let Some(dot) = raw.rfind('.')
            && dot > 0
        {
            (&raw[..dot], &raw[dot..])
        } else {
            (raw, "")
        }
    } else {
        (raw, "")
    };

    let transformed = match mode {
        0 => stem.to_lowercase(),
        1 => {
            let mut out = String::with_capacity(stem.len());
            let mut cap_next = true;
            for ch in stem.chars() {
                if ch.is_alphanumeric() {
                    if cap_next {
                        for uc in ch.to_uppercase() {
                            out.push(uc);
                        }
                        cap_next = false;
                    } else {
                        for lc in ch.to_lowercase() {
                            out.push(lc);
                        }
                    }
                } else {
                    out.push(ch);
                    cap_next = true;
                }
            }
            out
        }
        2 => stem.to_uppercase(),
        _ => stem.to_string(),
    };
    format!("{transformed}{ext}")
}

struct InputDialogWindow {
    focus_handle: FocusHandle,
    prompt: String,
    action_label: String,
    preserve_ext: bool,
    show_case_controls: bool,
    input: Entity<TextInput>,
    on_confirm: Option<ConfirmCallback>,
}

impl InputDialogWindow {
    #[allow(clippy::too_many_arguments)]
    fn new(
        prompt: String,
        action_label: String,
        initial_text: String,
        select_stem_only: bool,
        show_case_controls: bool,
        on_confirm: ConfirmCallback,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        let dlg_weak = cx.weak_entity();
        let dlg_weak_esc = cx.weak_entity();
        let input = cx.new(|cx| {
            let mut ti = TextInput::new("", cx)
                .on_submit(move |_, _, window, cx| {
                    let _ = dlg_weak.update(cx, |this, cx| {
                        this.submit(window, cx);
                    });
                })
                .on_escape(move |window, cx| {
                    let _ = dlg_weak_esc.update(cx, |_, _| {
                        window.remove_window();
                    });
                });
            ti.set_text(initial_text, cx);
            if select_stem_only {
                ti.select_filename_stem(false, cx);
            }
            ti
        });
        let input_focus = input.read(cx).focus_handle.clone();
        input_focus.focus(window, cx);

        Self {
            focus_handle,
            prompt,
            action_label,
            preserve_ext: select_stem_only,
            show_case_controls,
            input,
            on_confirm: Some(on_confirm),
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).text.clone();
        if let Some(cb) = self.on_confirm.take() {
            window.remove_window();
            cx.defer(move |cx| cb(text, cx));
        } else {
            window.remove_window();
        }
    }

    fn apply_case(&mut self, mode: usize, window: &mut Window, cx: &mut Context<Self>) {
        let preserve = self.preserve_ext;
        self.input.update(cx, |ti, cx| {
            let next = transform_case(&ti.text, mode, preserve);
            ti.set_text(next, cx);
            if preserve {
                ti.select_filename_stem(false, cx);
            }
            ti.focus_handle.focus(window, cx);
        });
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, _cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        if ks.key == "escape" || (is_secondary_modifier(&ks.modifiers) && ks.key == "w") {
            window.remove_window();
        }
    }
}

impl Drop for InputDialogWindow {
    fn drop(&mut self) {
        INPUT_WIN.with(|c| *c.borrow_mut() = None);
    }
}

impl Focusable for InputDialogWindow {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for InputDialogWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppState>().theme_for(window.appearance());
        self.input.update(cx, |ti, _| {
            ti.apply_colors(theme.text, theme.card_bg, theme.border, theme.accent);
        });

        let case_row = self.show_case_controls.then(|| {
            let labels = [
                (0usize, "case-lower", tr("Lowercase")),
                (1usize, "case-title", tr("Title Case")),
                (2usize, "case-upper", tr("Uppercase")),
            ];
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .children(labels.into_iter().map(|(mode, id, label)| {
                    div()
                        .id(id)
                        .flex_1()
                        .py_1()
                        .px_2()
                        .rounded_md()
                        .bg(theme.card_bg)
                        .border_1()
                        .border_color(theme.border)
                        .text_xs()
                        .text_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.hover_bg))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.apply_case(mode, window, cx);
                        }))
                        .child(label)
                }))
        });

        div()
            .id("input-dialog-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .bg(theme.window_bg)
            .text_color(theme.text)
            .p_4()
            .flex()
            .flex_col()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_secondary)
                            .child(self.prompt.clone()),
                    )
                    .child(self.input.clone())
                    .children(case_row),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(
                        div()
                            .id("input-dlg-cancel")
                            .px_3p5()
                            .py_1p5()
                            .rounded_md()
                            .bg(theme.card_bg)
                            .border_1()
                            .border_color(theme.border)
                            .text_sm()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.hover_bg))
                            .on_click(|_, window, _| window.remove_window())
                            .child(tr("Cancel")),
                    )
                    .child(
                        div()
                            .id("input-dlg-ok")
                            .px_4()
                            .py_1p5()
                            .rounded_md()
                            .bg(theme.accent)
                            .text_color(theme.accent_fg)
                            .text_sm()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .cursor_pointer()
                            .hover(|s| s.opacity(0.9))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.submit(window, cx);
                            }))
                            .child(self.action_label.clone()),
                    ),
            )
    }
}

#[allow(clippy::too_many_arguments)]
pub fn open_native_input_dialog(
    title: &str,
    prompt: &str,
    action_label: &str,
    initial_text: &str,
    select_stem_only: bool,
    show_case_controls: bool,
    _scheme: ColorScheme,
    cx: &mut App,
    on_confirm: impl FnOnce(String, &mut App) + 'static,
) {
    if let Some(prev) = INPUT_WIN.with(|c| c.borrow_mut().take()) {
        let _ = prev.update(cx, |_, window, _| window.remove_window());
    }

    let title = title.to_string();
    let prompt = prompt.to_string();
    let action_label = action_label.to_string();
    let initial_text = initial_text.to_string();
    let height = if show_case_controls { 176.0 } else { 142.0 };
    let bounds = Bounds::centered(None, size(px(390.0), px(height)), cx);
    let cb: ConfirmCallback = Box::new(on_confirm);

    let task = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            kind: WindowKind::Normal,
            is_resizable: false,
            ..base_window_options()
        },
        move |window, cx| {
            window.set_window_title(&title);
            crate::app_state::apply_window_text_scale(window, cx);
            cx.new(|cx| {
                InputDialogWindow::new(
                    prompt,
                    action_label,
                    initial_text,
                    select_stem_only,
                    show_case_controls,
                    cb,
                    window,
                    cx,
                )
            })
        },
    );
    cx.spawn(async move |cx| {
        if let Ok(handle) = task.await {
            let _ = cx.update(|_| {
                INPUT_WIN.with(|c| *c.borrow_mut() = Some(handle));
            });
        }
    })
    .detach();
}
