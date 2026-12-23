use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use gpui::{
    App, Bounds, Context, FocusHandle, Focusable, KeyDownEvent, ObjectFit, Window, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div, img, prelude::*, px, size, svg,
};

use crate::app_state::{AppState, base_window_options, is_secondary_modifier, sp};
use crate::fs_model::{FileCategory, FileEntry, format_size, format_timestamp};
use crate::i18n::tr;

thread_local! {
    static QUICKLOOK_WIN: RefCell<Option<WindowHandle<QuickLookWindow>>> = const { RefCell::new(None) };
}

enum PreviewContent {
    Image(PathBuf),
    Text(String),
    Summary,
}

struct QuickLookWindow {
    focus_handle: FocusHandle,
    path: PathBuf,
    entry: Option<FileEntry>,
    preview: PreviewContent,
    step_tx: Option<async_channel::Sender<isize>>,
}

fn load_preview_content(path: &Path, entry: Option<&FileEntry>) -> PreviewContent {
    if let Some(e) = entry {
        if e.is_image_previewable {
            return PreviewContent::Image(path.to_path_buf());
        }
        if !e.is_dir && matches!(e.category, FileCategory::Text | FileCategory::Code) {
            if let Ok(mut f) = fs::File::open(path) {
                let mut buf = Vec::new();
                let limit = 64 * 1024;
                if f.by_ref().take(limit as u64).read_to_end(&mut buf).is_ok() && !buf.contains(&0)
                {
                    let mut text = String::from_utf8_lossy(&buf).into_owned();
                    if e.size > limit as u64 {
                        text.push_str("\n\n…");
                    }
                    return PreviewContent::Text(text);
                }
            }
        }
    }
    PreviewContent::Summary
}

impl QuickLookWindow {
    fn new(
        path: PathBuf,
        step_tx: Option<async_channel::Sender<isize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        let entry = FileEntry::from_path(&path, &HashSet::new());
        let preview = load_preview_content(&path, entry.as_ref());
        Self {
            focus_handle,
            path,
            entry,
            preview,
            step_tx,
        }
    }

    fn set_path(
        &mut self,
        path: PathBuf,
        step_tx: Option<async_channel::Sender<isize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.path = path;
        if step_tx.is_some() {
            self.step_tx = step_tx;
        }
        self.entry = FileEntry::from_path(&self.path, &HashSet::new());
        self.preview = load_preview_content(&self.path, self.entry.as_ref());
        let title = self
            .entry
            .as_ref()
            .map(|e| e.name.clone())
            .unwrap_or_else(|| self.path.to_string_lossy().into_owned());
        window.set_window_title(&title);
        cx.notify();
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, _cx: &mut Context<Self>) {
        let ks = &event.keystroke;
        if ks.key == "escape"
            || ks.key == "space"
            || (is_secondary_modifier(&ks.modifiers) && ks.key == "w")
        {
            QUICKLOOK_WIN.with(|c| *c.borrow_mut() = None);
            window.remove_window();
            return;
        }
        let delta = match ks.key.as_str() {
            "left" | "up" => Some(-1),
            "right" | "down" => Some(1),
            _ => None,
        };
        if let Some(d) = delta
            && let Some(tx) = self.step_tx.as_ref()
        {
            let _ = tx.try_send(d);
        }
    }
}

impl Drop for QuickLookWindow {
    fn drop(&mut self) {
        QUICKLOOK_WIN.with(|c| *c.borrow_mut() = None);
    }
}

impl Focusable for QuickLookWindow {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for QuickLookWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<AppState>().theme_for(window.appearance());
        let date_fmt = cx.global::<AppState>().settings.date_format;
        let name = self
            .entry
            .as_ref()
            .map(|e| e.name.clone())
            .unwrap_or_else(|| self.path.to_string_lossy().into_owned());
        let subtitle = self
            .entry
            .as_ref()
            .map(|e| {
                if e.is_dir {
                    e.type_description()
                } else {
                    format!("{} • {}", e.type_description(), format_size(e.size))
                }
            })
            .unwrap_or_default();

        let body: gpui::AnyElement = match &self.preview {
            PreviewContent::Image(p) => div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .child(
                    img(p.clone())
                        .max_w_full()
                        .max_h_full()
                        .object_fit(ObjectFit::Contain)
                        .rounded_md(),
                )
                .into_any_element(),
            PreviewContent::Text(content) => div()
                .id("ql-text-scroll")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .p_4()
                .child(
                    div()
                        .w_full()
                        .p_3()
                        .rounded_lg()
                        .bg(theme.card_bg)
                        .border_1()
                        .border_color(theme.subtle_border)
                        .text_xs()
                        .font_family("monospace")
                        .text_color(theme.text)
                        .child(content.clone()),
                )
                .into_any_element(),
            PreviewContent::Summary => {
                let use_system_icons = cx.global::<AppState>().settings.use_system_icons;
                let sys_icon = if use_system_icons {
                    self.entry.as_ref().and_then(|e| {
                        crate::system_icons::resolve_linux_raster_icon(e).or_else(|| {
                            crate::system_icons::system_icon_task(e).and_then(|(k, src)| {
                                crate::system_icons::generate_system_icon(&k, &src)
                            })
                        })
                    })
                } else {
                    None
                };
                let icon_path = self
                    .entry
                    .as_ref()
                    .map(|e| {
                        let raw = if use_system_icons {
                            e.plain_adwaita_icon_path()
                        } else {
                            e.adwaita_icon_path()
                        };
                        theme.themed_icon_path(raw)
                    })
                    .unwrap_or_else(|| "adwaita/mimetypes/application-x-generic.svg".into());
                let icon_el = if let Some(path) = sys_icon {
                    img(path)
                        .size(sp(96.0))
                        .object_fit(gpui::ObjectFit::Contain)
                        .into_any_element()
                } else {
                    svg().path(icon_path).size(sp(96.0)).into_any_element()
                };
                let modified = self
                    .entry
                    .as_ref()
                    .map(|e| format_timestamp(e.modified, date_fmt))
                    .unwrap_or_else(|| "—".to_string());
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .p_6()
                    .child(icon_el)
                    .child(
                        div()
                            .text_base()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_center()
                            .child(name.clone()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.text_secondary)
                            .child(subtitle.clone()),
                    )
                    .child(div().text_xs().text_color(theme.text_muted).child(format!(
                        "{}: {}",
                        tr("Modified"),
                        modified
                    )))
                    .into_any_element()
            }
        };

        div()
            .id("quicklook-root")
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .bg(theme.window_bg)
            .text_color(theme.text)
            .flex()
            .flex_col()
            .child(
                div()
                    .px_4()
                    .py_2p5()
                    .bg(theme.headerbar_bg)
                    .border_b_1()
                    .border_color(theme.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(name),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_secondary)
                                    .truncate()
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        div()
                            .id("ql-open-btn")
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .bg(theme.card_bg)
                            .border_1()
                            .border_color(theme.border)
                            .text_xs()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.hover_bg))
                            .on_click(cx.listener(|this, _, window, _| {
                                let _ = crate::fs_ops::open_with_default_app(&this.path);
                                QUICKLOOK_WIN.with(|c| *c.borrow_mut() = None);
                                window.remove_window();
                            }))
                            .child(tr("Open")),
                    ),
            )
            .child(body)
    }
}

pub fn is_visible() -> bool {
    QUICKLOOK_WIN.with(|c| c.borrow().is_some())
}

pub fn toggle(
    _window: &Window,
    paths: &[PathBuf],
    step_tx: &async_channel::Sender<isize>,
    cx: &mut App,
) {
    let existing = QUICKLOOK_WIN.with(|c| c.borrow_mut().take());
    if let Some(handle) = existing {
        if handle
            .update(cx, |_, window, _| window.remove_window())
            .is_ok()
        {
            return;
        }
    }

    let Some(first) = paths.first().cloned() else {
        return;
    };
    let title = first
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Preview")
        .to_string();
    let tx = step_tx.clone();
    let bounds = Bounds::centered(None, size(px(620.0), px(520.0)), cx);
    let task = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(400.0), px(340.0))),
            kind: WindowKind::Normal,
            ..base_window_options()
        },
        move |window, cx| {
            window.set_window_title(&title);
            crate::app_state::apply_window_text_scale(window, cx);
            cx.new(|cx| QuickLookWindow::new(first, Some(tx), window, cx))
        },
    );
    cx.spawn(async move |cx| {
        if let Ok(handle) = task.await {
            let _ = cx.update(|_| {
                QUICKLOOK_WIN.with(|c| *c.borrow_mut() = Some(handle));
            });
        }
    })
    .detach();
}

pub fn update_if_visible(
    paths: &[PathBuf],
    step_tx: Option<&async_channel::Sender<isize>>,
    cx: &mut App,
) {
    let existing = QUICKLOOK_WIN.with(|c| c.borrow().clone());
    let Some(handle) = existing else {
        return;
    };
    if let Some(first) = paths.first().cloned() {
        let tx = step_tx.cloned();
        if handle
            .update(cx, |win, window, cx| win.set_path(first, tx, window, cx))
            .is_err()
        {
            QUICKLOOK_WIN.with(|c| *c.borrow_mut() = None);
        }
    } else {
        let _ = handle.update(cx, |_, window, _| window.remove_window());
        QUICKLOOK_WIN.with(|c| *c.borrow_mut() = None);
    }
}
