use std::cell::RefCell;
use std::time::Instant;

use gpui::{
    App, Bounds, Context, Window, WindowBounds, WindowHandle, WindowKind, WindowOptions, div,
    prelude::*, px, size,
};

use crate::app_state::{AppState, base_window_options, sp};
use crate::config::ColorScheme;
use crate::fs_model::format_size;
use crate::fs_ops::{TransferKind, TransferProgress};
use crate::i18n::tr;

struct ProgressState {
    started_at: Instant,
    active: bool,
    opening: bool,
    window: Option<WindowHandle<ProgressWindow>>,
    title: String,
    detail: String,
    pct: f32,
    verb: &'static str,
}

thread_local! {
    static PROGRESS_STATE: RefCell<Option<ProgressState>> = const { RefCell::new(None) };
}

struct ProgressWindow {
    title: String,
    detail: String,
    pct: f32,
}

impl Render for ProgressWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppState>().theme_for(window.appearance());
        let frac = (self.pct / 100.0).clamp(0.0, 1.0);

        div()
            .size_full()
            .bg(theme.window_bg)
            .text_color(theme.text)
            .p_4()
            .flex()
            .flex_col()
            .justify_center()
            .gap_2p5()
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .truncate()
                    .child(self.title.clone()),
            )
            .child(
                div()
                    .w_full()
                    .h(sp(6.0))
                    .rounded_full()
                    .bg(theme.border)
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(gpui::relative(frac))
                            .rounded_full()
                            .bg(theme.accent),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .child(self.detail.clone()),
            )
    }
}

pub fn begin_transfer_progress(_scheme: ColorScheme, _cx: &mut App) {
    PROGRESS_STATE.with(|cell| {
        let mut guard = cell.borrow_mut();
        if let Some(st) = guard.as_mut() {
            st.started_at = Instant::now();
            st.active = true;
            st.pct = 0.0;
        } else {
            *guard = Some(ProgressState {
                started_at: Instant::now(),
                active: true,
                opening: false,
                window: None,
                title: String::new(),
                detail: String::new(),
                pct: 0.0,
                verb: tr("Copying"),
            });
        }
    });
}

pub fn update_transfer_progress(p: &TransferProgress, _scheme: ColorScheme, cx: &mut App) {
    let verb = match p.kind {
        TransferKind::Copy => tr("Copying"),
        TransferKind::Move => tr("Moving"),
    };
    let title = if p.current_name.is_empty() {
        format!("{verb}…")
    } else if p.total_items > 1 {
        let item_num = (p.done_items + 1).min(p.total_items);
        format!(
            "{verb} \"{}\" ({item_num} / {})",
            p.current_name, p.total_items
        )
    } else {
        format!("{verb} \"{}\"", p.current_name)
    };
    let pct = if p.total_bytes > 0 {
        (p.copied_bytes as f32 / p.total_bytes as f32 * 100.0).clamp(0.0, 100.0)
    } else if p.total_items > 0 {
        (p.done_items as f32 / p.total_items as f32 * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    let detail = if p.total_bytes > 0 {
        format!(
            "{} / {} ({:.0}%)",
            format_size(p.copied_bytes),
            format_size(p.total_bytes),
            pct
        )
    } else {
        format!("{} / {}", p.done_items, p.total_items)
    };

    enum Action {
        None,
        Update(WindowHandle<ProgressWindow>),
        Open,
    }

    let action = PROGRESS_STATE.with(|cell| {
        let mut guard = cell.borrow_mut();
        let Some(st) = guard.as_mut() else {
            return Action::None;
        };
        if !st.active {
            return Action::None;
        }
        st.title = title.clone();
        st.detail = detail.clone();
        st.pct = pct;
        st.verb = verb;

        if let Some(handle) = st.window.clone() {
            Action::Update(handle)
        } else if !st.opening
            && (st.started_at.elapsed().as_millis() >= 150 || p.total_bytes > 5_000_000)
        {
            st.opening = true;
            Action::Open
        } else {
            Action::None
        }
    });

    match action {
        Action::None => {}
        Action::Update(handle) => {
            let _ = handle.update(cx, |win, window, cx| {
                window.set_window_title(verb);
                win.title = title;
                win.detail = detail;
                win.pct = pct;
                cx.notify();
            });
        }
        Action::Open => {
            let bounds = Bounds::centered(None, size(px(380.0), px(108.0)), cx);
            let task = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    kind: WindowKind::Normal,
                    is_resizable: false,
                    ..base_window_options()
                },
                move |window, cx| {
                    window.set_window_title(verb);
                    crate::app_state::apply_window_text_scale(window, cx);
                    cx.new(|_| ProgressWindow { title, detail, pct })
                },
            );
            cx.spawn(async move |cx| {
                if let Ok(handle) = task.await {
                    let _ = cx.update(|cx| {
                        let still_active = PROGRESS_STATE.with(|cell| {
                            let mut guard = cell.borrow_mut();
                            if let Some(st) = guard.as_mut() {
                                st.opening = false;
                                if st.active {
                                    st.window = Some(handle.clone());
                                    return Some((
                                        st.verb,
                                        st.title.clone(),
                                        st.detail.clone(),
                                        st.pct,
                                    ));
                                }
                            }
                            None
                        });
                        if let Some((v, t, d, p)) = still_active {
                            let _ = handle.update(cx, |win, window, cx| {
                                window.set_window_title(v);
                                win.title = t;
                                win.detail = d;
                                win.pct = p;
                                cx.notify();
                            });
                        } else {
                            let _ = handle.update(cx, |_, window, _| window.remove_window());
                        }
                    });
                }
            })
            .detach();
        }
    }
}

pub fn finish_transfer_progress(cx: &mut App) {
    let handle = PROGRESS_STATE.with(|cell| {
        let mut guard = cell.borrow_mut();
        if let Some(st) = guard.as_mut() {
            st.active = false;
            st.opening = false;
            return st.window.take();
        }
        None
    });
    if let Some(handle) = handle {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
    }
}
