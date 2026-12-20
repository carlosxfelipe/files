use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{AnimationExt, Context, MouseButton, SharedString, div, img, prelude::*, rems, svg};

use crate::app_state::{AppState, sp};
use crate::config::CustomFolderIcon;
use crate::fs_model::{FileEntry, PlaceKind, format_size};
use crate::i18n::tr;
use crate::thumbnails::video_thumb_key;

use super::{
    DragFilesPreview, DraggedFiles, FilesWindow, external_drag_payload_for_files,
    with_current_dir_drop, with_folder_drop,
};

impl FilesWindow {
    pub(super) fn render_grid_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = cx.global::<AppState>().settings.clone();
        let icon_px = settings.grid_icon_px();
        let cell_w = settings.grid_cell_width();
        let tab = self.active();
        let current_dir = match &tab.place {
            PlaceKind::Directory(p) => Some(p.clone()),
            _ => None,
        };
        let drop_accent = self.theme.accent;

        if let Some(ref err) = tab.error {
            self.visible_item_bounds.borrow_mut().clear();
            return self.render_empty_state(
                "icons/info.svg",
                tr("Unable to Open Location"),
                err.clone(),
                None,
                cx,
            );
        }
        if tab.loading && tab.visible_entries.is_empty() {
            self.visible_item_bounds.borrow_mut().clear();
            let label = if tab.search_open && !tab.search_query.trim().is_empty() {
                tr("Searching…")
            } else {
                tr("Loading…")
            };
            return self.render_loading_state(label);
        }
        if !tab.loading && tab.visible_entries.is_empty() {
            self.visible_item_bounds.borrow_mut().clear();
            let title = if tab.search_open && !tab.search_query.trim().is_empty() {
                tr("No Results Found")
            } else {
                tr("Folder is Empty")
            };
            return self.render_empty_state("icons/folder.svg", title, String::new(), current_dir, cx);
        }

        let entries = tab.visible_entries.clone();
        let selected = tab.selected_paths.clone();
        let show_thumbs = settings.show_image_thumbnails;
        let (custom_icons, custom_colors) = {
            let ud = &cx.global::<AppState>().user_data;
            (ud.custom_folder_icons.clone(), ud.custom_folder_colors.clone())
        };

        let mut cells = Vec::with_capacity(entries.len());
        for (idx, entry) in entries.into_iter().enumerate() {
            let is_selected = selected.contains(&entry.path);
            cells.push(self.render_grid_cell(
                idx,
                entry,
                is_selected,
                icon_px,
                cell_w,
                show_thumbs,
                &custom_icons,
                &custom_colors,
                cx,
            ));
        }

        div()
            .id("grid-scroll")
            .track_scroll(&self.grid_scroll_handle)
            .size_full()
            .overflow_y_scroll()
            .border_2()
            .border_color(gpui::transparent_black())
            .p_4()
            .pb_10()
            .when_some(current_dir, |d, dir| {
                with_current_dir_drop(d, dir, drop_accent, cx)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event, window, cx| {
                    cx.stop_propagation();
                    this.begin_rubber_band(event, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    this.focus_handle.focus(window, cx);
                    this.open_context_menu(event.position, None, window, cx);
                }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2p5()
                    .on_children_prepainted({
                        let ib = self.visible_item_bounds.clone();
                        move |bounds, _, _| {
                            *ib.borrow_mut() = bounds;
                        }
                    })
                    .children(cells),
            )
            .into_any_element()
    }

    fn render_grid_cell(
        &self,
        idx: usize,
        entry: FileEntry,
        is_selected: bool,
        icon_px: f32,
        cell_w: f32,
        show_thumbs: bool,
        custom_icons: &HashMap<PathBuf, CustomFolderIcon>,
        custom_colors: &HashMap<PathBuf, String>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let theme = &self.theme;
        let path_for_ctx = entry.path.clone();
        let is_starred = entry.is_starred;
        let is_dir = entry.is_dir;
        let entry_path = entry.path.clone();
        let icon_asset = theme.themed_icon_path(entry.adwaita_icon_path());
        let drag_icon = icon_asset.clone();
        let name = entry.name.clone();
        let max_label_chars = (((cell_w - 12.0) / 5.8).floor() as usize).max(10) * 3;
        let display_name = truncate_middle_label(&name, max_label_chars);
        let sub_label = if entry.is_dir {
            String::new()
        } else {
            format_size(entry.size)
        };
        let in_trash = matches!(self.active().place, PlaceKind::Trash);

        let drag_paths = if is_selected && !self.active().selected_paths.is_empty() {
            self.active()
                .selected_entries()
                .into_iter()
                .map(|e| e.path)
                .collect::<Vec<_>>()
        } else {
            vec![entry_path.clone()]
        };
        let drag_count = drag_paths.len();
        let drag_label: SharedString = name.clone().into();
        let preview_bg = theme.elevated_bg;
        let preview_border = theme.border;
        let preview_text = theme.text;
        let preview_accent = theme.accent;
        let drop_accent = theme.accent;
        let drop_dir_target = entry_path.clone();

        let custom_or_app_icon =
            self.resolve_custom_folder_icon(&entry, custom_icons, custom_colors);
        let video_thumb = if show_thumbs {
            video_thumb_key(&entry)
                .and_then(|k| self.video_thumbs.get(&k).and_then(|opt| opt.clone()))
        } else {
            None
        };

        let icon_el = if let Some((icon_src, contain)) = custom_or_app_icon {
            let mut el = img(icon_src).size(sp(icon_px));
            if contain {
                el = el.object_fit(gpui::ObjectFit::Contain);
            }
            el.into_any_element()
        } else if show_thumbs && entry.is_image_previewable {
            div()
                .size(sp(icon_px))
                .rounded_md()
                .overflow_hidden()
                .bg(theme.card_bg)
                .border_1()
                .border_color(theme.subtle_border)
                .flex()
                .items_center()
                .justify_center()
                .child(
                    img(entry.path.clone())
                        .size(sp(icon_px))
                        .object_fit(gpui::ObjectFit::Cover),
                )
                .into_any_element()
        } else if let Some(thumb_path) = video_thumb {
            div()
                .size(sp(icon_px))
                .rounded_md()
                .overflow_hidden()
                .bg(theme.card_bg)
                .border_1()
                .border_color(theme.subtle_border)
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    img(thumb_path)
                        .size(sp(icon_px))
                        .object_fit(gpui::ObjectFit::Cover),
                )
                .child(
                    div()
                        .absolute()
                        .bottom_1()
                        .right_1()
                        .size(sp(18.0))
                        .rounded_full()
                        .bg(gpui::black().opacity(0.62))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            svg()
                                .path("icons/play.svg")
                                .size(sp(10.0))
                                .text_color(gpui::white()),
                        ),
                )
                .into_any_element()
        } else {
            img(icon_asset.clone())
                .size(sp(icon_px))
                .into_any_element()
        };

        div()
            .id(("grid-item", idx))
            .w(sp(cell_w))
            .px_1p5()
            .py_2()
            .rounded_lg()
            .cursor_pointer()
            .bg(if is_selected {
                theme.selection_bg
            } else {
                gpui::transparent_black()
            })
            .border_1()
            .border_color(if is_selected {
                theme.selection_border
            } else {
                gpui::transparent_black()
            })
            .hover(|s| {
                if is_selected {
                    s
                } else {
                    s.bg(theme.hover_bg)
                }
            })
            .flex()
            .flex_col()
            .items_center()
            .gap_1p5()
            .relative()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event, window, cx| {
                    this.handle_entry_mouse_down(idx, event, window, cx);
                }),
            )
            .on_click(cx.listener(move |this, event, window, cx| {
                this.handle_entry_clicked(idx, event, window, cx);
            }))
            .when(!in_trash, |d| {
                d.on_drag(
                    DraggedFiles { paths: drag_paths },
                    move |_, cursor_offset, _, cx| {
                        let label = drag_label.clone();
                        let icon_path = drag_icon.clone();
                        cx.new(move |_| DragFilesPreview {
                            icon_path,
                            label,
                            count: drag_count,
                            cursor_offset,
                            bg: preview_bg,
                            border: preview_border,
                            text: preview_text,
                            accent: preview_accent,
                        })
                    },
                )
                .external_drag_payload(|dragged: &DraggedFiles, _, _| {
                    external_drag_payload_for_files(dragged)
                })
            })
            .when(is_dir && !in_trash, |d| {
                with_folder_drop(
                    d,
                    drop_dir_target,
                    move |style| {
                        style
                            .bg(drop_accent.opacity(0.22))
                            .border_color(drop_accent)
                    },
                    cx,
                )
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.focus_handle.focus(window, cx);
                    if !this.active().selected_paths.contains(&path_for_ctx) {
                        this.active_mut().select_single(idx);
                        cx.notify();
                    }
                    this.open_context_menu(
                        event.position,
                        Some(path_for_ctx.clone()),
                        window,
                        cx,
                    );
                }),
            )
            .when(is_starred, |d| {
                d.child(
                    div().absolute().top_1p5().right_1p5().child(
                        svg()
                            .path("icons/star-filled.svg")
                            .size(sp(12.0))
                            .text_color(theme.star_color),
                    ),
                )
            })
            .child(icon_el)
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .text_xs()
                    .line_height(rems(15.0 / 16.0))
                    .font_weight(if is_selected {
                        gpui::FontWeight::SEMIBOLD
                    } else {
                        gpui::FontWeight::NORMAL
                    })
                    .text_center()
                    .text_color(theme.text)
                    .line_clamp(3)
                    .text_ellipsis()
                    .child(display_name),
            )
            .when(!sub_label.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(rems(10.5 / 16.0))
                        .text_color(theme.text_muted)
                        .child(sub_label),
                )
            })
            .into_any_element()
    }

    pub(super) fn render_loading_state(&self, label: &str) -> gpui::AnyElement {
        let theme = &self.theme;
        div()
            .id("loading-state")
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .p_8()
            .child(
                svg()
                    .path("icons/spinner.svg")
                    .size(sp(32.0))
                    .text_color(theme.accent)
                    .with_animation(
                        "view-loading-spinner",
                        gpui::Animation::new(std::time::Duration::from_millis(800))
                            .repeat()
                            .with_easing(gpui::linear),
                        |el, delta| {
                            el.with_transformation(gpui::Transformation::rotate(
                                gpui::percentage(delta),
                            ))
                        },
                    ),
            )
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(theme.text_secondary)
                    .child(label.to_string()),
            )
            .into_any_element()
    }

    pub(super) fn render_empty_state(
        &self,
        icon: &'static str,
        title: &str,
        subtitle: String,
        drop_dir: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let theme = &self.theme;
        let drop_accent = theme.accent;
        div()
            .id("empty-state")
            .size_full()
            .border_2()
            .border_color(gpui::transparent_black())
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .p_8()
            .when_some(drop_dir, |d, dir| {
                with_current_dir_drop(d, dir, drop_accent, cx)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.focus_handle.focus(window, cx);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    this.focus_handle.focus(window, cx);
                    this.open_context_menu(event.position, None, window, cx);
                }),
            )
            .child(
                svg()
                    .path(icon)
                    .size(sp(56.0))
                    .text_color(theme.text_muted.opacity(0.45)),
            )
            .child(
                div()
                    .text_base()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_secondary)
                    .child(title.to_string()),
            )
            .when(!subtitle.is_empty(), |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .text_center()
                        .child(subtitle),
                )
            })
            .into_any_element()
    }
}

fn truncate_middle_label(name: &str, max_chars: usize) -> String {
    let total = name.chars().count();
    if total <= max_chars || max_chars <= 5 {
        return name.to_string();
    }
    let keep = max_chars - 1;
    let tail_len = (keep * 2 / 5).max(4).min(keep - 1);
    let head_len = keep - tail_len;
    let head: String = name.chars().take(head_len).collect();
    let tail: String = name.chars().skip(total - tail_len).collect();
    format!("{}…{}", head.trim_end(), tail.trim_start())
}

#[cfg(test)]
mod tests {
    use super::truncate_middle_label;

    #[test]
    fn middle_truncation_keeps_distinguishing_suffix() {
        let a = "Screen Recording iPhone 16 Very Long Device Name 05-12-2026 at 02.20.04 (1).mp4";
        let b = "Screen Recording iPhone 16 Very Long Device Name 05-12-2026 at 02.20.04.mp4";
        let ta = truncate_middle_label(a, 54);
        let tb = truncate_middle_label(b, 54);
        assert!(ta.ends_with("(1).mp4"));
        assert!(tb.ends_with("04.mp4"));
        assert_ne!(ta, tb);
    }
}
