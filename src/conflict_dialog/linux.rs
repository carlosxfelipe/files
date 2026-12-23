use std::cell::RefCell;
use std::path::Path;

use gpui::{
    App, Bounds, Context, FocusHandle, Focusable, KeyDownEvent, Window, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, div, prelude::*, px, size, svg,
};

use crate::app_state::{AppState, base_window_options, is_secondary_modifier, sp};
use crate::config::ColorScheme;
use crate::fs_ops::{ConflictAction, TransferKind};
use crate::i18n::tr;

type ResolveCallback = Box<dyn FnOnce(Option<(ConflictAction, bool)>, &mut App)>;

thread_local! {
    static CONFLICT_WIN: RefCell<Option<WindowHandle<ConflictDialogWindow>>> = const { RefCell::new(None) };
}

fn conflict_message(name: &str, is_dir: bool, kind: TransferKind) -> String {
    let template = match (is_dir, kind) {
        (true, TransferKind::Copy) => tr(
            "A folder named “%s” already exists in this location. Do you want to replace it with the one you’re copying?",
        ),
        (true, TransferKind::Move) => tr(
            "A folder named “%s” already exists in this location. Do you want to replace it with the one you’re moving?",
        ),
        (false, TransferKind::Copy) => tr(
            "An item named “%s” already exists in this location. Do you want to replace it with the one you’re copying?",
        ),
        (false, TransferKind::Move) => tr(
            "An item named “%s” already exists in this location. Do you want to replace it with the one you’re moving?",
        ),
    };
    template.replace("%s", name)
}

struct ConflictDialogWindow {
    focus_handle: FocusHandle,
    message: String,
    is_dir: bool,
    apply_all: bool,
    on_resolve: Option<ResolveCallback>,
}

impl ConflictDialogWindow {
    fn new(
        message: String,
        is_dir: bool,
        on_resolve: ResolveCallback,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        Self {
            focus_handle,
            message,
            is_dir,
            apply_all: false,
            on_resolve: Some(on_resolve),
        }
    }

    fn finish(
        &mut self,
        res: Option<(ConflictAction, bool)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(cb) = self.on_resolve.take() {
            window.remove_window();
            cx.defer(move |cx| cb(res, cx));
        } else {
            window.remove_window();
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        if ks.key == "escape" || (is_secondary_modifier(&ks.modifiers) && ks.key == "w") {
            self.finish(None, window, cx);
        } else if ks.key == "enter" {
            let all = self.apply_all;
            self.finish(Some((ConflictAction::Replace, all)), window, cx);
        }
    }
}

impl Drop for ConflictDialogWindow {
    fn drop(&mut self) {
        CONFLICT_WIN.with(|c| *c.borrow_mut() = None);
    }
}

impl Focusable for ConflictDialogWindow {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ConflictDialogWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let use_system_icons = cx.global::<AppState>().settings.use_system_icons;
        let theme = cx.global::<AppState>().theme_for(window.appearance());
        let sys_icon = use_system_icons
            .then(|| crate::system_icons::resolve_linux_generic_icon(self.is_dir))
            .flatten();
        let icon_asset = if self.is_dir {
            theme.themed_icon_path("adwaita/places/folder.svg")
        } else {
            "adwaita/mimetypes/text-x-generic.svg".into()
        };
        let icon_el = if let Some(path) = sys_icon {
            gpui::img(path)
                .size(sp(48.0))
                .object_fit(gpui::ObjectFit::Contain)
                .flex_shrink_0()
                .into_any_element()
        } else {
            svg()
                .path(icon_asset)
                .size(sp(48.0))
                .flex_shrink_0()
                .into_any_element()
        };

        div()
            .id("conflict-dialog-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .bg(theme.window_bg)
            .text_color(theme.text)
            .p_5()
            .flex()
            .flex_col()
            .justify_between()
            .gap_4()
            .child(
                div().flex().items_start().gap_4().child(icon_el).child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(self.message.clone()),
                        )
                        .child(
                            div()
                                .id("conflict-apply-all")
                                .flex()
                                .items_center()
                                .gap_2()
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.apply_all = !this.apply_all;
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .size(sp(16.0))
                                        .rounded(sp(4.0))
                                        .border_1()
                                        .border_color(if self.apply_all {
                                            theme.accent
                                        } else {
                                            theme.border
                                        })
                                        .bg(if self.apply_all {
                                            theme.accent
                                        } else {
                                            theme.card_bg
                                        })
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_xs()
                                        .text_color(theme.accent_fg)
                                        .child(if self.apply_all { "✓" } else { "" }),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child(tr("Apply to All")),
                                ),
                        ),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap_2()
                    .child(
                        div()
                            .id("conflict-skip")
                            .px_3p5()
                            .py_1p5()
                            .rounded_md()
                            .bg(theme.card_bg)
                            .border_1()
                            .border_color(theme.border)
                            .text_sm()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.hover_bg))
                            .on_click(cx.listener(|this, _, window, cx| {
                                let all = this.apply_all;
                                this.finish(Some((ConflictAction::Skip, all)), window, cx);
                            }))
                            .child(tr("Skip")),
                    )
                    .child(
                        div()
                            .id("conflict-stop")
                            .px_3p5()
                            .py_1p5()
                            .rounded_md()
                            .bg(theme.card_bg)
                            .border_1()
                            .border_color(theme.border)
                            .text_sm()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.hover_bg))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.finish(None, window, cx);
                            }))
                            .child(tr("Stop")),
                    )
                    .child(
                        div()
                            .id("conflict-replace")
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
                                let all = this.apply_all;
                                this.finish(Some((ConflictAction::Replace, all)), window, cx);
                            }))
                            .child(tr("Replace")),
                    ),
            )
    }
}

pub fn open_native_conflict_dialog(
    name: &str,
    _icon_path: &Path,
    is_dir: bool,
    kind: TransferKind,
    _scheme: ColorScheme,
    cx: &mut App,
    on_resolve: impl FnOnce(Option<(ConflictAction, bool)>, &mut App) + 'static,
) {
    if let Some(prev) = CONFLICT_WIN.with(|c| c.borrow_mut().take()) {
        let _ = prev.update(cx, |_, window, _| window.remove_window());
    }

    let message = conflict_message(name, is_dir, kind);
    let bounds = Bounds::centered(None, size(px(460.0), px(188.0)), cx);
    let cb: ResolveCallback = Box::new(on_resolve);

    let task = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            kind: WindowKind::Normal,
            is_resizable: false,
            ..base_window_options()
        },
        move |window, cx| {
            window.set_window_title(tr("Replace existing item?"));
            crate::app_state::apply_window_text_scale(window, cx);
            cx.new(|cx| ConflictDialogWindow::new(message, is_dir, cb, window, cx))
        },
    );
    cx.spawn(async move |cx| {
        if let Ok(handle) = task.await {
            let _ = cx.update(|_| {
                CONFLICT_WIN.with(|c| *c.borrow_mut() = Some(handle));
            });
        }
    })
    .detach();
}
