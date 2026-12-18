use std::path::PathBuf;

use gpui::{Context, MouseButton, div, img, prelude::*, px, svg};

use crate::app_state::{AppState, notify_all_windows_settings};
use crate::config::ListColumnConfig;
use crate::fs_model::{FileEntry, PlaceKind, format_size, format_timestamp};
use crate::fs_ops::{ConflictAction, TransferBatch};
use crate::i18n::tr;
use crate::thumbnails::{existing_cached_thumbnail, video_thumb_key};

use super::{FilesWindow, ToastState};

#[derive(Debug, Clone)]
pub enum ConfirmKind {
    DeletePermanently { paths: Vec<PathBuf> },
    EmptyTrash,
}

#[derive(Debug, Clone)]
pub struct ConflictDialogState {
    pub batch: TransferBatch,
    pub src_entry: FileEntry,
    pub dst_entry: FileEntry,
    pub suggested_name: String,
    pub rename_expanded: bool,
    pub apply_to_all: bool,
}

fn fmt_tr(template: &str, arg: &str) -> String {
    template.replacen("%s", arg, 1)
}

#[derive(Debug, Clone)]
pub enum ModalDialog {
    NewFolder,
    Rename { target: PathBuf },
    RenameBookmark { path: PathBuf },
    Confirm(ConfirmKind),
    Conflict(ConflictDialogState),
    VisibleColumns,
}

impl FilesWindow {
    pub(super) fn render_toast(&self, toast: &ToastState) -> impl IntoElement {
        let theme = &self.theme;
        let bg = if toast.is_error {
            theme.danger
        } else {
            theme.elevated_bg
        };
        let fg = if toast.is_error {
            gpui::white()
        } else {
            theme.text
        };

        div()
            .absolute()
            .bottom_5()
            .left(px(230.0))
            .right(px(140.0))
            .flex()
            .justify_center()
            .child(
                div()
                    .px_4()
                    .py_2()
                    .rounded_full()
                    .bg(bg)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_lg()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(fg)
                    .child(toast.message.clone()),
            )
    }

    pub(super) fn render_modal(
        &self,
        modal: &ModalDialog,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = &self.theme;
        let date_fmt = cx.global::<AppState>().settings.date_format;

        let card_content = match modal {
            ModalDialog::NewFolder => self.render_input_modal(
                tr("New Folder"),
                tr("Folder name"),
                tr("Create"),
                cx,
            ),
            ModalDialog::Rename { .. } | ModalDialog::RenameBookmark { .. } => {
                self.render_input_modal(tr("Rename"), tr("Name"), tr("Rename"), cx)
            }
            ModalDialog::Confirm(kind) => {
                let (title, body, action_label) = match kind {
                    ConfirmKind::DeletePermanently { paths } => {
                        let body = if paths.len() == 1 {
                            format!(
                                "{} \"{}\"?",
                                tr("Are you sure you want to permanently delete"),
                                paths[0]
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("item")
                            )
                        } else {
                            format!(
                                "{} {} {}?",
                                tr("Are you sure you want to permanently delete"),
                                paths.len(),
                                tr("items")
                            )
                        };
                        (tr("Delete Permanently"), body, tr("Delete"))
                    }
                    ConfirmKind::EmptyTrash => (
                        tr("Empty Trash"),
                        tr("All items in the Trash will be permanently lost.").to_string(),
                        tr("Empty Trash"),
                    ),
                };

                div()
                    .w(px(380.0))
                    .p_5()
                    .rounded_xl()
                    .bg(theme.elevated_bg)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_xl()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_center()
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.text_secondary)
                                    .text_center()
                                    .child(body),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2p5()
                            .child(
                                div()
                                    .id("modal-cancel")
                                    .flex_1()
                                    .cursor_pointer()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(theme.text.opacity(0.08))
                                    .hover(|s| s.bg(theme.text.opacity(0.16)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.modal = None;
                                        this.focus_handle.focus(window, cx);
                                        cx.notify();
                                    }))
                                    .child(tr("Cancel")),
                            )
                            .child(
                                div()
                                    .id("modal-confirm")
                                    .flex_1()
                                    .cursor_pointer()
                                    .py_2()
                                    .rounded_lg()
                                    .bg(theme.danger)
                                    .hover(|s| s.bg(theme.danger.opacity(0.84)))
                                    .text_color(gpui::white())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_active_dialog(window, cx);
                                    }))
                                    .child(action_label),
                            ),
                    )
                    .into_any_element()
            }
            ModalDialog::Conflict(info) => {
                let show_thumbs = cx.global::<AppState>().settings.show_image_thumbnails;
                let item_row = |header: &'static str, entry: &FileEntry| {
                    let size_lbl = if entry.is_dir {
                        tr("Folder").to_string()
                    } else {
                        format_size(entry.size)
                    };
                    let mod_lbl = format_timestamp(entry.modified, date_fmt);
                    let thumb_path = if !show_thumbs {
                        None
                    } else if entry.is_image_previewable {
                        Some(entry.path.clone())
                    } else {
                        video_thumb_key(entry).and_then(|k| {
                            self.video_thumbs
                                .get(&k)
                                .and_then(|opt| opt.clone())
                                .or_else(|| existing_cached_thumbnail(&k))
                        })
                    };
                    let icon_el = if let Some(tp) = thumb_path {
                        div()
                            .size(px(48.0))
                            .rounded_md()
                            .overflow_hidden()
                            .bg(theme.card_bg)
                            .border_1()
                            .border_color(theme.subtle_border)
                            .child(img(tp).size(px(48.0)).object_fit(gpui::ObjectFit::Cover))
                            .into_any_element()
                    } else {
                        img(theme.themed_icon_path(entry.adwaita_icon_path()))
                            .size(px(48.0))
                            .into_any_element()
                    };
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(icon_el)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.text)
                                        .child(header),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child(format!("{} {}", tr("Size:"), size_lbl)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme.text_secondary)
                                        .child(format!("{} {}", tr("Last modified:"), mod_lbl)),
                                ),
                        )
                };

                let dest_dir_name = info
                    .batch
                    .dest_dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("/");
                let primary_text = if info.dst_entry.is_dir {
                    fmt_tr(tr("Replace folder “%s”?"), &info.dst_entry.name)
                } else {
                    fmt_tr(tr("Replace file “%s”?"), &info.dst_entry.name)
                };
                let cmp_text = if info.dst_entry.is_dir {
                    fmt_tr(
                        tr("Another folder with the same name already exists in “%s”."),
                        dest_dir_name,
                    )
                } else {
                    match (info.src_entry.modified, info.dst_entry.modified) {
                        (Some(s), Some(d)) if s > d => fmt_tr(
                            tr("An older file with the same name already exists in “%s”."),
                            dest_dir_name,
                        ),
                        (Some(s), Some(d)) if s < d => fmt_tr(
                            tr("A newer file with the same name already exists in “%s”."),
                            dest_dir_name,
                        ),
                        _ => fmt_tr(
                            tr("Another file with the same name already exists in “%s”."),
                            dest_dir_name,
                        ),
                    }
                };
                let extra_text = if info.dst_entry.is_dir {
                    tr("Replacing it will remove all files in the folder.")
                } else {
                    tr("Replacing it will overwrite its content.")
                };
                let subtitle = format!("{}\n{}", cmp_text, extra_text);
                let orig_label = if info.dst_entry.is_dir {
                    tr("Original Folder")
                } else {
                    tr("Original File")
                };
                let replace_label = if info.src_entry.is_dir && info.dst_entry.is_dir {
                    tr("Merge With")
                } else {
                    tr("Replace With")
                };
                let window_title = if info.src_entry.is_dir && info.dst_entry.is_dir {
                    tr("Merge Folder")
                } else if info.src_entry.is_dir != info.dst_entry.is_dir {
                    tr("File and Folder Conflict")
                } else {
                    tr("File Conflict")
                };

                let rename_text = self.dialog_input.read(cx).text.trim().to_string();
                let can_rename = !rename_text.is_empty() && rename_text != info.dst_entry.name;
                let suggested_reset = info.suggested_name.clone();
                let rename_expanded = info.rename_expanded;

                div()
                    .w(px(500.0))
                    .rounded_xl()
                    .bg(theme.window_bg)
                    .border_1()
                    .border_color(theme.border)
                    .shadow_xl()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .h(px(46.0))
                            .px_2p5()
                            .rounded_t(px(11.0))
                            .bg(theme.headerbar_bg)
                            .border_b_1()
                            .border_color(theme.border)
                            .relative()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(theme.text)
                                            .child(window_title),
                                    ),
                            )
                            .child(
                                div()
                                    .id("conflict-cancel")
                                    .cursor_pointer()
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .bg(theme.text.opacity(0.08))
                                    .hover(|s| s.bg(theme.text.opacity(0.16)))
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.resolve_conflict(None, window, cx);
                                    }))
                                    .child(tr("Cancel")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .when(rename_expanded, |d| {
                                        d.child(
                                            div()
                                                .id("conflict-rename")
                                                .px_3()
                                                .py_1()
                                                .rounded_md()
                                                .bg(if can_rename {
                                                    theme.accent
                                                } else {
                                                    theme.accent.opacity(0.45)
                                                })
                                                .text_color(theme.accent_fg)
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .when(can_rename, |d| {
                                                    let next_name = rename_text.clone();
                                                    d.cursor_pointer()
                                                        .hover(|s| s.bg(theme.accent.opacity(0.84)))
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                this.resolve_conflict(
                                                                    Some(ConflictAction::Rename(
                                                                        next_name.clone(),
                                                                    )),
                                                                    window,
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                })
                                                .child(tr("Rename")),
                                        )
                                    })
                                    .when(!rename_expanded, |d| {
                                        d.child(
                                            div()
                                                .id("conflict-replace")
                                                .cursor_pointer()
                                                .px_3()
                                                .py_1()
                                                .rounded_md()
                                                .bg(theme.accent)
                                                .hover(|s| s.bg(theme.accent.opacity(0.84)))
                                                .text_color(theme.accent_fg)
                                                .text_xs()
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.resolve_conflict(
                                                        Some(ConflictAction::Replace),
                                                        window,
                                                        cx,
                                                    );
                                                }))
                                                .child(tr("Replace")),
                                        )
                                    })
                                    .child(
                                        div()
                                            .id("conflict-skip")
                                            .cursor_pointer()
                                            .px_3()
                                            .py_1()
                                            .rounded_md()
                                            .bg(theme.text.opacity(0.08))
                                            .hover(|s| s.bg(theme.text.opacity(0.16)))
                                            .text_xs()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.resolve_conflict(
                                                    Some(ConflictAction::Skip),
                                                    window,
                                                    cx,
                                                );
                                            }))
                                            .child(tr("Skip")),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .px_5()
                            .py_4()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_center()
                                            .max_w(px(440.0))
                                            .child(primary_text),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text_secondary)
                                            .text_center()
                                            .max_w(px(440.0))
                                            .child(subtitle),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_3()
                                    .child(item_row(orig_label, &info.dst_entry))
                                    .child(item_row(replace_label, &info.src_entry)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .child(
                                        div()
                                            .id("conflict-expander")
                                            .cursor_pointer()
                                            .flex()
                                            .items_center()
                                            .gap_1p5()
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                if let Some(ModalDialog::Conflict(ref mut st)) =
                                                    this.modal
                                                {
                                                    st.rename_expanded = !st.rename_expanded;
                                                    if st.rename_expanded {
                                                        this.dialog_input.update(cx, |inp, cx| {
                                                            inp.select_filename_stem(
                                                                st.dst_entry.is_dir,
                                                                cx,
                                                            );
                                                            inp.focus_handle.focus(window, cx);
                                                        });
                                                    }
                                                    cx.notify();
                                                }
                                            }))
                                            .child(
                                                svg()
                                                    .path(if rename_expanded {
                                                        "icons/chevron-down.svg"
                                                    } else {
                                                        "icons/chevron-right.svg"
                                                    })
                                                    .size(px(12.0))
                                                    .text_color(theme.text_secondary),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .text_color(theme.text)
                                                    .child(tr(
                                                        "Select a new name for the destination",
                                                    )),
                                            ),
                                    )
                                    .when(rename_expanded, |d| {
                                        d.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .child(self.dialog_input.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .id("conflict-reset-name")
                                                        .cursor_pointer()
                                                        .px_3()
                                                        .py_1p5()
                                                        .rounded_md()
                                                        .bg(theme.elevated_bg)
                                                        .border_1()
                                                        .border_color(theme.border)
                                                        .hover(|s| s.bg(theme.card_bg))
                                                        .text_xs()
                                                        .on_click(cx.listener(
                                                            move |this, _, window, cx| {
                                                                let s = suggested_reset.clone();
                                                                this.dialog_input.update(
                                                                    cx,
                                                                    |inp, cx| {
                                                                        inp.set_text_cursor_end(
                                                                            s, cx,
                                                                        );
                                                                        inp.focus_handle
                                                                            .focus(window, cx);
                                                                    },
                                                                );
                                                                cx.notify();
                                                            },
                                                        ))
                                                        .child(tr("Reset")),
                                                ),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .id("conflict-apply-all")
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .when(rename_expanded, |d| d.opacity(0.45))
                                    .when(!rename_expanded, |d| {
                                        d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(ModalDialog::Conflict(ref mut st)) =
                                                this.modal
                                            {
                                                st.apply_to_all = !st.apply_to_all;
                                                cx.notify();
                                            }
                                        }))
                                    })
                                    .child(
                                        div()
                                            .size(px(16.0))
                                            .rounded(px(4.0))
                                            .border_1()
                                            .border_color(if info.apply_to_all {
                                                theme.accent
                                            } else {
                                                theme.border
                                            })
                                            .bg(if info.apply_to_all {
                                                theme.accent
                                            } else {
                                                theme.view_bg
                                            })
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .when(info.apply_to_all, |b| {
                                                b.child(
                                                    svg()
                                                        .path("icons/check.svg")
                                                        .size(px(11.0))
                                                        .text_color(gpui::white()),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme.text)
                                            .child(tr(
                                                "Apply this action to all files and folders",
                                            )),
                                    ),
                            ),
                    )
                    .into_any_element()
            }
            ModalDialog::VisibleColumns => self.render_visible_columns_modal(cx),
        };

        div()
            .id("modal-backdrop")
            .absolute()
            .inset_0()
            .bg(gpui::black().opacity(0.35))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.modal = None;
                    this.focus_handle.focus(window, cx);
                    cx.notify();
                }),
            )
            .child(card_content)
    }

    fn render_input_modal(
        &self,
        title: &'static str,
        label: &'static str,
        confirm_label: &'static str,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let theme = &self.theme;
        div()
            .w(px(420.0))
            .rounded_xl()
            .bg(theme.window_bg)
            .border_1()
            .border_color(theme.border)
            .shadow_xl()
            .overflow_hidden()
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .h(px(46.0))
                    .px_4()
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme.text)
                            .child(title),
                    )
                    .child(
                        div()
                            .id("modal-input-cancel")
                            .cursor_pointer()
                            .absolute()
                            .left_3()
                            .size(px(26.0))
                            .rounded_full()
                            .bg(theme.text.opacity(0.08))
                            .hover(|s| s.bg(theme.text.opacity(0.16)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.modal = None;
                                this.focus_handle.focus(window, cx);
                                cx.notify();
                            }))
                            .child(
                                svg()
                                    .path("icons/close.svg")
                                    .size(px(12.0))
                                    .text_color(theme.text),
                            ),
                    ),
            )
            .child(
                div()
                    .px_5()
                    .pb_5()
                    .pt_1()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .rounded_xl()
                            .bg(theme.elevated_bg)
                            .border_1()
                            .border_color(theme.border)
                            .p_3()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(div().text_xs().text_color(theme.text_muted).child(label))
                            .child(self.dialog_input.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_center()
                            .child(
                                div()
                                    .id("modal-input-confirm")
                                    .cursor_pointer()
                                    .px_8()
                                    .py_2()
                                    .rounded_full()
                                    .bg(theme.accent)
                                    .hover(|s| s.bg(theme.accent.opacity(0.84)))
                                    .text_color(theme.accent_fg)
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_active_dialog(window, cx);
                                    }))
                                    .child(confirm_label),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn render_visible_columns_modal(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let theme = &self.theme;
        let current_dir = match &self.active().place {
            PlaceKind::Directory(p) => Some(p.clone()),
            _ => None,
        };
        let subtitle = self.active().place.title();
        let settings = cx.global::<AppState>().settings.clone();
        let is_folder_custom = current_dir
            .as_ref()
            .is_some_and(|d| settings.folder_list_columns.contains_key(d));
        let columns: Vec<ListColumnConfig> = settings
            .columns_for_dir(current_dir.as_deref())
            .to_vec();
        let col_count = columns.len();

        fn mutate_columns<F: FnOnce(&mut Vec<ListColumnConfig>)>(
            dir: Option<PathBuf>,
            cx: &mut Context<FilesWindow>,
            f: F,
        ) {
            let s = &mut cx.global_mut::<AppState>().settings;
            if let Some(d) = dir
                && let Some(custom) = s.folder_list_columns.get_mut(&d)
            {
                f(custom);
            } else {
                f(&mut s.list_columns);
            }
            notify_all_windows_settings(cx);
        }

        let render_switch = |id: (&'static str, usize), checked: bool| {
            let track_bg = if checked {
                theme.accent
            } else {
                theme.text.opacity(0.22)
            };
            div()
                .id(id)
                .cursor_pointer()
                .w(px(38.0))
                .h(px(21.0))
                .rounded_full()
                .bg(track_bg)
                .p(px(2.0))
                .flex()
                .items_center()
                .when(checked, |d| d.justify_end())
                .child(
                    div()
                        .size(px(17.0))
                        .rounded_full()
                        .bg(gpui::white())
                        .shadow_sm(),
                )
        };

        let mut rows = Vec::with_capacity(col_count + 1);
        rows.push(
            div()
                .px_4()
                .py_2p5()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .pl(px(26.0))
                        .text_sm()
                        .text_color(theme.text)
                        .child(tr("Name")),
                )
                .into_any_element(),
        );

        for (idx, col_cfg) in columns.iter().enumerate() {
            let col = col_cfg.column;
            let visible = col_cfg.visible;
            let dir_toggle = current_dir.clone();
            let dir_up = current_dir.clone();
            let dir_down = current_dir.clone();
            let can_up = idx > 0;
            let can_down = idx + 1 < col_count;

            rows.push(
                div()
                    .px_4()
                    .py_2()
                    .border_t_1()
                    .border_color(theme.subtle_border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .id(("vc-up", idx))
                                            .size(px(20.0))
                                            .rounded_sm()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .when(can_up, |d| {
                                                d.cursor_pointer()
                                                    .hover(|s| s.bg(theme.hover_bg))
                                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                        cx.stop_propagation();
                                                    })
                                                    .on_click(cx.listener(move |_, _, _, cx| {
                                                        mutate_columns(
                                                            dir_up.clone(),
                                                            cx,
                                                            |cols| cols.swap(idx, idx - 1),
                                                        );
                                                    }))
                                            })
                                            .child(
                                                svg()
                                                    .path("icons/up.svg")
                                                    .size(px(11.0))
                                                    .text_color(if can_up {
                                                        theme.text_secondary
                                                    } else {
                                                        theme.text_muted.opacity(0.30)
                                                    }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id(("vc-down", idx))
                                            .size(px(20.0))
                                            .rounded_sm()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .when(can_down, |d| {
                                                d.cursor_pointer()
                                                    .hover(|s| s.bg(theme.hover_bg))
                                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                                        cx.stop_propagation();
                                                    })
                                                    .on_click(cx.listener(move |_, _, _, cx| {
                                                        mutate_columns(
                                                            dir_down.clone(),
                                                            cx,
                                                            |cols| cols.swap(idx, idx + 1),
                                                        );
                                                    }))
                                            })
                                            .child(
                                                svg()
                                                    .path("icons/down.svg")
                                                    .size(px(11.0))
                                                    .text_color(if can_down {
                                                        theme.text_secondary
                                                    } else {
                                                        theme.text_muted.opacity(0.30)
                                                    }),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme.text)
                                    .child(tr(col.label_key())),
                            ),
                    )
                    .child(
                        render_switch(("vc-switch", idx), visible)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |_, _, _, cx| {
                                mutate_columns(dir_toggle.clone(), cx, |cols| {
                                    if let Some(c) = cols.get_mut(idx) {
                                        c.visible = !c.visible;
                                    }
                                });
                            })),
                    )
                    .into_any_element(),
            );
        }

        let dir_scope = current_dir.clone();

        div()
            .w(px(480.0))
            .max_h(px(520.0))
            .rounded_xl()
            .bg(theme.window_bg)
            .border_1()
            .border_color(theme.border)
            .shadow_xl()
            .overflow_hidden()
            .flex()
            .flex_col()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .h(px(52.0))
                    .px_4()
                    .rounded_t(px(11.0))
                    .bg(theme.headerbar_bg)
                    .border_b_1()
                    .border_color(theme.border)
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(theme.text)
                                    .child(tr("Visible Columns")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        div()
                            .id("vc-close")
                            .cursor_pointer()
                            .absolute()
                            .left_3()
                            .size(px(26.0))
                            .rounded_full()
                            .bg(theme.text.opacity(0.08))
                            .hover(|s| s.bg(theme.text.opacity(0.16)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.modal = None;
                                this.focus_handle.focus(window, cx);
                                cx.notify();
                            }))
                            .child(
                                svg()
                                    .path("icons/close.svg")
                                    .size(px(12.0))
                                    .text_color(theme.text),
                            ),
                    ),
            )
            .child(
                div()
                    .id("vc-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .p_4()
                    .child(
                        div()
                            .rounded_xl()
                            .bg(theme.elevated_bg)
                            .border_1()
                            .border_color(theme.border)
                            .flex()
                            .flex_col()
                            .children(rows),
                    ),
            )
            .when_some(dir_scope, |d, dir| {
                d.child(
                    div()
                        .px_4()
                        .py_3()
                        .rounded_b(px(11.0))
                        .bg(theme.headerbar_bg)
                        .border_t_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.text)
                                .child(tr("Only Apply to Current Folder")),
                        )
                        .child(
                            render_switch(("vc-folder-only", 0), is_folder_custom)
                                .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                    cx.stop_propagation();
                                })
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    let s = &mut cx.global_mut::<AppState>().settings;
                                    if s.folder_list_columns.contains_key(&dir) {
                                        s.folder_list_columns.remove(&dir);
                                    } else {
                                        let seed = s.list_columns.clone();
                                        s.folder_list_columns.insert(dir.clone(), seed);
                                    }
                                    notify_all_windows_settings(cx);
                                })),
                        ),
                )
            })
            .into_any_element()
    }
}
