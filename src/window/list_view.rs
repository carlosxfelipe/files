use gpui::{Context, CursorStyle, MouseButton, SharedString, div, img, prelude::*, px, svg};

use crate::app_state::{AppState, notify_all_windows_settings, sp};
use crate::config::{ListColumn, SortBy};
use crate::fs_model::{PlaceKind, format_size, format_timestamp};
use crate::i18n::tr;

use super::{
    DragFilesPreview, DraggedFiles, FilesWindow, external_drag_payload_for_files,
    with_current_dir_drop, with_folder_drop,
};

impl FilesWindow {
    pub(super) fn render_list_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let settings = cx.global::<AppState>().settings.clone();
        let row_h = settings.list_row_height();
        let tab = self.active();
        let current_drop_dir = match &tab.place {
            PlaceKind::Directory(p) => Some(p.clone()),
            _ => None,
        };
        let list_drop_accent = theme.accent;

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
            return self.render_empty_state(
                "icons/folder.svg",
                title,
                String::new(),
                current_drop_dir,
                cx,
            );
        }

        let entries = tab.visible_entries.clone();
        let selected = tab.selected_paths.clone();
        let (custom_icons, custom_colors) = {
            let ud = &cx.global::<AppState>().user_data;
            (ud.custom_folder_icons.clone(), ud.custom_folder_colors.clone())
        };

        let current_dir = match &tab.place {
            PlaceKind::Directory(p) => Some(p.as_path()),
            _ => None,
        };
        let name_width = settings
            .name_column_width
            .unwrap_or(280.0)
            .clamp(140.0, 700.0);
        let visible_columns: Vec<(ListColumn, f32)> = settings
            .columns_for_dir(current_dir)
            .iter()
            .filter(|c| c.visible)
            .map(|c| (c.column, c.effective_width()))
            .collect();

        let in_trash = matches!(tab.place, PlaceKind::Trash);
        let selected_all_paths = if !selected.is_empty() {
            tab.selected_entries()
                .into_iter()
                .map(|e| e.path)
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let mut rows = Vec::with_capacity(entries.len());
        for (idx, entry) in entries.into_iter().enumerate() {
            let is_selected = selected.contains(&entry.path);
            let path_for_ctx = entry.path.clone();
            let path_for_star = entry.path.clone();
            let is_starred = entry.is_starred;
            let is_dir = entry.is_dir;
            let entry_path = entry.path.clone();
            let size_str = if entry.is_dir {
                "—".to_string()
            } else {
                format_size(entry.size)
            };
            let mod_str = format_timestamp(entry.modified, settings.date_format);
            let acc_str = format_timestamp(entry.accessed, settings.date_format);
            let cre_str = format_timestamp(entry.created, settings.date_format);
            let type_desc = entry.type_description();
            let detailed_type = entry.detailed_type_description();
            let owner_str = entry.owner.clone();
            let group_str = entry.group.clone();
            let perm_str = entry.permissions_text.clone();
            let icon_path = theme.themed_icon_path(entry.adwaita_icon_path());
            let drag_icon = icon_path.clone();
            let custom_or_app_icon =
                self.resolve_custom_folder_icon(&entry, &custom_icons, &custom_colors);
            let entry_name = entry.name;

            let drag_paths = if is_selected && !selected_all_paths.is_empty() {
                selected_all_paths.clone()
            } else {
                vec![entry_path.clone()]
            };
            let drag_count = drag_paths.len();
            let drag_label: SharedString = entry_name.clone().into();
            let preview_bg = theme.elevated_bg;
            let preview_border = theme.border;
            let preview_text = theme.text;
            let preview_accent = theme.accent;
            let drop_accent = theme.accent;
            let drop_dir_target = entry_path.clone();

            rows.push(
                div()
                    .id(("list-row", idx))
                    .group("list-row")
                    .h(sp(row_h))
                    .px_3()
                    .rounded_md()
                    .border_b_1()
                    .border_color(theme.subtle_border)
                    .cursor_pointer()
                    .bg(if is_selected {
                        theme.selection_bg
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
                    .items_center()
                    .gap_3()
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
                                    .border_1()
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
                    .child(
                        div()
                            .w(sp(name_width))
                            .flex_shrink_0()
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .child(
                                if let Some((icon_src, contain)) = custom_or_app_icon {
                                    let mut el = img(icon_src).size(sp(20.0));
                                    if contain {
                                        el = el.object_fit(gpui::ObjectFit::Contain);
                                    }
                                    el
                                } else {
                                    img(icon_path).size(sp(20.0))
                                },
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(if is_selected {
                                        gpui::FontWeight::SEMIBOLD
                                    } else {
                                        gpui::FontWeight::NORMAL
                                    })
                                    .truncate()
                                    .child(entry_name),
                            ),
                    )
                    .children(visible_columns.iter().map(|&(col, width)| {
                        let cell_text = match col {
                            ListColumn::Size => size_str.clone(),
                            ListColumn::Type => type_desc.clone(),
                            ListColumn::Owner => owner_str.clone(),
                            ListColumn::Group => group_str.clone(),
                            ListColumn::Permissions => perm_str.clone(),
                            ListColumn::Modified => mod_str.clone(),
                            ListColumn::Accessed => acc_str.clone(),
                            ListColumn::Created => cre_str.clone(),
                            ListColumn::DetailedType => detailed_type.clone(),
                        };
                        div()
                            .w(sp(width))
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .truncate()
                            .child(cell_text)
                    }))
                    .child(div().flex_1().min_w_0())
                    .child(
                        div()
                            .id(("row-star", idx))
                            .w(sp(28.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .opacity(if is_starred { 1.0 } else { 0.0 })
                            .group_hover("list-row", |s| s.opacity(1.0))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_star_for_paths(std::slice::from_ref(&path_for_star), cx);
                            }))
                            .child(
                                svg()
                                    .path(if is_starred {
                                        "icons/star-filled.svg"
                                    } else {
                                        "icons/star.svg"
                                    })
                                    .size(sp(14.0))
                                    .text_color(if is_starred {
                                        theme.star_color
                                    } else {
                                        theme.text_muted
                                    }),
                            ),
                    ),
            );
        }

        let col_header = |id: &'static str, label: &'static str, col: SortBy| {
            let active = settings.sort_by == col;
            div()
                .id(id)
                .cursor_pointer()
                .flex()
                .items_center()
                .gap_1()
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(if active {
                    theme.text
                } else {
                    theme.text_muted
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |_, _, _, cx| {
                    let s = &mut cx.global_mut::<AppState>().settings;
                    if s.sort_by == col {
                        s.sort_descending = !s.sort_descending;
                    } else {
                        s.sort_by = col;
                        s.sort_descending = false;
                    }
                    notify_all_windows_settings(cx);
                }))
                .child(label)
                .when(active, |d| {
                    d.child(
                        svg()
                            .path(if settings.sort_descending {
                                "icons/chevron-down.svg"
                            } else {
                                "icons/chevron-up.svg"
                            })
                            .size(sp(11.0))
                            .text_color(theme.accent),
                    )
                })
        };

        let static_header = |label: &'static str| {
            div()
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .truncate()
                .child(label)
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .h(sp(30.0))
                    .px_4()
                    .border_b_1()
                    .border_color(theme.border)
                    .bg(theme.card_bg)
                    .flex()
                    .items_center()
                    .gap_3()
                    .child({
                        let resizing_name = self.col_resizing.is_some_and(|r| r.column.is_none());
                        div()
                            .w(sp(name_width))
                            .h_full()
                            .flex_shrink_0()
                            .relative()
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(col_header("col-name", tr("Name"), SortBy::Name)),
                            )
                            .child(
                                div()
                                    .id("col-resize-name")
                                    .absolute()
                                    .right(px(-10.0))
                                    .top_0()
                                    .bottom_0()
                                    .w(px(10.0))
                                    .cursor(CursorStyle::ResizeLeftRight)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                                            cx.stop_propagation();
                                            if event.click_count >= 2 {
                                                this.reset_column_width(None, cx);
                                            } else {
                                                this.col_resizing = Some(super::ColumnResizeState {
                                                    column: None,
                                                    start_x: event.position.x,
                                                    start_width: name_width,
                                                });
                                                cx.notify();
                                            }
                                        }),
                                    )
                                    .child(
                                        div()
                                            .w(px(1.5))
                                            .h(px(14.0))
                                            .rounded_full()
                                            .bg(if resizing_name {
                                                theme.accent
                                            } else {
                                                theme.border
                                            }),
                                    ),
                            )
                    })
                    .children(visible_columns.iter().enumerate().map(|(col_idx, &(col, width))| {
                        let inner = match col {
                            ListColumn::Size => {
                                col_header("col-size", tr("Size"), SortBy::Size).into_any_element()
                            }
                            ListColumn::Type => {
                                col_header("col-type", tr("Type"), SortBy::Type).into_any_element()
                            }
                            ListColumn::Owner => static_header(tr("Owner")).into_any_element(),
                            ListColumn::Group => static_header(tr("Group")).into_any_element(),
                            ListColumn::Permissions => {
                                static_header(tr("Permissions")).into_any_element()
                            }
                            ListColumn::Modified => {
                                col_header("col-mod", tr("Modified"), SortBy::Modified)
                                    .into_any_element()
                            }
                            ListColumn::Accessed => {
                                static_header(tr("Accessed")).into_any_element()
                            }
                            ListColumn::Created => static_header(tr("Created")).into_any_element(),
                            ListColumn::DetailedType => {
                                col_header("col-det-type", tr("Detailed Type"), SortBy::Type)
                                    .into_any_element()
                            }
                        };
                        let resizing_this = self
                            .col_resizing
                            .is_some_and(|r| r.column == Some(col));
                        div()
                            .w(sp(width))
                            .h_full()
                            .flex_shrink_0()
                            .relative()
                            .flex()
                            .items_center()
                            .child(div().flex_1().min_w_0().child(inner))
                            .child(
                                div()
                                    .id(("col-resize", col_idx))
                                    .absolute()
                                    .right(px(-10.0))
                                    .top_0()
                                    .bottom_0()
                                    .w(px(10.0))
                                    .cursor(CursorStyle::ResizeLeftRight)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                                            cx.stop_propagation();
                                            if event.click_count >= 2 {
                                                this.reset_column_width(Some(col), cx);
                                            } else {
                                                this.col_resizing = Some(super::ColumnResizeState {
                                                    column: Some(col),
                                                    start_x: event.position.x,
                                                    start_width: width,
                                                });
                                                cx.notify();
                                            }
                                        }),
                                    )
                                    .child(
                                        div()
                                            .w(px(1.5))
                                            .h(px(14.0))
                                            .rounded_full()
                                            .bg(if resizing_this {
                                                theme.accent
                                            } else {
                                                theme.border
                                            }),
                                    ),
                            )
                    }))
                    .child(div().flex_1().min_w_0())
                    .child(div().w(sp(28.0)).flex_shrink_0()),
            )
            .child(
                div()
                    .id("list-scroll")
                    .track_scroll(&self.list_scroll_handle)
                    .flex_1()
                    .overflow_y_scroll()
                    .border_2()
                    .border_color(gpui::transparent_black())
                    .px_2p5()
                    .py_1()
                    .pb_10()
                    .when_some(current_drop_dir, |d, dir| {
                        with_current_dir_drop(d, dir, list_drop_accent, cx)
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
                            .flex_col()
                            .on_children_prepainted({
                                let ib = self.visible_item_bounds.clone();
                                move |bounds, _, _| {
                                    *ib.borrow_mut() = bounds;
                                }
                            })
                            .children(rows),
                    ),
            )
            .into_any_element()
    }
}
