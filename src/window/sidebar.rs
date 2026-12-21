use std::path::PathBuf;

use gpui::{Context, CursorStyle, MouseButton, MouseDownEvent, Window, div, prelude::*, px, svg};

use crate::app_state::{AppState, notify_all_windows_user_data, sp};
use crate::config::{QuickAccessItem, standard_dirs};
use crate::fs_model::{PlaceKind, format_size};
use crate::i18n::tr;

use super::{
    DraggedFiles, FilesWindow, SidebarMenuState, SidebarResizeState, any_can_drop_to_trash,
    with_folder_drop,
};

impl FilesWindow {
    pub(super) fn render_sidebar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = &self.theme;
        let dirs = standard_dirs();
        let active_place = &self.active().place;
        let bookmarks = cx.global::<AppState>().user_data.bookmarks.clone();
        let quick_access = cx.global::<AppState>().settings.quick_access.clone();
        #[cfg(target_os = "macos")]
        let top_pad = if !window.is_fullscreen() {
            px(44.0)
        } else {
            px(12.0)
        };
        #[cfg(not(target_os = "macos"))]
        let top_pad = sp(12.0);

        let mut places: Vec<(&'static str, String, PlaceKind)> = Vec::new();
        for item in QuickAccessItem::ALL {
            if !quick_access.is_visible(item) {
                continue;
            }
            let target = match item {
                QuickAccessItem::Recent => Some(("icons/recent.svg", PlaceKind::Recent)),
                QuickAccessItem::Starred => Some(("icons/star-filled.svg", PlaceKind::Starred)),
                QuickAccessItem::Trash => Some(("icons/trash.svg", PlaceKind::Trash)),
                QuickAccessItem::Home => {
                    Some(("icons/home.svg", PlaceKind::Directory(dirs.home.clone())))
                }
                QuickAccessItem::Applications => Some(PathBuf::from("/Applications"))
                    .filter(|p| p.is_dir())
                    .map(|p| ("icons/apps.svg", PlaceKind::Directory(p))),
                QuickAccessItem::Desktop => dirs
                    .desktop
                    .as_ref()
                    .map(|p| ("icons/folder-desktop.svg", PlaceKind::Directory(p.clone()))),
                QuickAccessItem::Documents => dirs.documents.as_ref().map(|p| {
                    (
                        "icons/folder-documents.svg",
                        PlaceKind::Directory(p.clone()),
                    )
                }),
                QuickAccessItem::Downloads => dirs
                    .downloads
                    .as_ref()
                    .map(|p| ("icons/folder-download.svg", PlaceKind::Directory(p.clone()))),
                QuickAccessItem::Pictures => dirs
                    .pictures
                    .as_ref()
                    .map(|p| ("icons/folder-pictures.svg", PlaceKind::Directory(p.clone()))),
                QuickAccessItem::Music => dirs
                    .music
                    .as_ref()
                    .map(|p| ("icons/folder-music.svg", PlaceKind::Directory(p.clone()))),
                QuickAccessItem::Videos => dirs
                    .videos
                    .as_ref()
                    .map(|p| ("icons/folder-videos.svg", PlaceKind::Directory(p.clone()))),
            };
            if let Some((icon, place)) = target {
                places.push((icon, tr(item.label_key()).to_string(), place));
            }
        }
        let has_places = !places.is_empty();
        let has_bookmarks = !bookmarks.is_empty();

        let place_row = |id_prefix: &'static str,
                         idx: usize,
                         icon: &'static str,
                         label: String,
                         target: PlaceKind,
                         removable_bookmark: Option<PathBuf>,
                         cx: &mut Context<Self>| {
            let selected = active_place == &target;
            let row_bg = if selected {
                theme.active_bg
            } else {
                gpui::transparent_black()
            };
            let icon_color = if selected {
                theme.text
            } else {
                theme.text.opacity(0.82)
            };
            let target_click = target.clone();
            let target_mid = target.clone();
            let target_ctx = target.clone();
            let target_drop = target.clone();
            let is_bm = removable_bookmark.is_some();
            let bm_label = is_bm.then(|| label.clone());
            let drop_tint = if matches!(target, PlaceKind::Trash) {
                theme.danger.opacity(0.18)
            } else {
                theme.accent.opacity(0.20)
            };
            let drop_border = if matches!(target, PlaceKind::Trash) {
                theme.danger
            } else {
                theme.accent
            };

            div()
                .id((id_prefix, idx))
                .group("sidebar-row")
                .cursor_pointer()
                .mx_2()
                .px_2p5()
                .py(sp(6.0))
                .rounded_md()
                .border_1()
                .border_color(gpui::transparent_black())
                .bg(row_bg)
                .hover(|s| s.bg(theme.hover_bg))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.open_new_tab(target_mid.clone(), cx);
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        this.focus_handle.focus(window, cx);
                        this.open_sidebar_menu(
                            SidebarMenuState {
                                position: event.position,
                                place: target_ctx.clone(),
                                is_bookmark: is_bm,
                                is_volume: false,
                                bookmark_name: bm_label.clone(),
                            },
                            window,
                            cx,
                        );
                    }),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.focus_handle.focus(window, cx);
                    this.navigate_to(target_click.clone(), cx);
                }))
                .when_some(
                    match &target_drop {
                        PlaceKind::Directory(dir) => Some(Ok(dir.clone())),
                        PlaceKind::Trash => Some(Err(())),
                        _ => None,
                    },
                    |d, kind| match kind {
                        Ok(dir) => with_folder_drop(
                            d,
                            dir,
                            move |style| style.bg(drop_tint).border_color(drop_border),
                            cx,
                        ),
                        Err(()) => d
                            .can_drop(|any, _, _| any_can_drop_to_trash(any))
                            .drag_over::<DraggedFiles>(move |style, _, _, _| {
                                style.bg(drop_tint).border_color(drop_border)
                            })
                            .drag_over::<gpui::ExternalPaths>(move |style, _, _, _| {
                                style.bg(drop_tint).border_color(drop_border)
                            })
                            .on_drop(cx.listener(|this, dragged: &DraggedFiles, _, cx| {
                                this.drop_paths_to_trash(dragged.paths.clone(), cx);
                            }))
                            .on_drop(cx.listener(|this, ext: &gpui::ExternalPaths, _, cx| {
                                this.drop_paths_to_trash(ext.paths().to_vec(), cx);
                            })),
                    },
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2p5()
                        .min_w_0()
                        .child(svg().path(icon).size(sp(15.0)).flex_shrink_0().text_color(icon_color))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(if selected {
                                    gpui::FontWeight::SEMIBOLD
                                } else {
                                    gpui::FontWeight::NORMAL
                                })
                                .text_color(if selected {
                                    theme.text
                                } else {
                                    theme.text.opacity(0.88)
                                })
                                .truncate()
                                .child(label),
                        ),
                )
                .when_some(removable_bookmark, |d, bm_path| {
                    d.child(
                        div()
                            .id(("rm-bm", idx))
                            .opacity(0.0)
                            .group_hover("sidebar-row", |s| s.opacity(0.75))
                            .hover(|s| s.opacity(1.0))
                            .p(sp(2.0))
                            .rounded_sm()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.global_mut::<AppState>()
                                    .user_data
                                    .remove_bookmark(&bm_path);
                                notify_all_windows_user_data(cx);
                            }))
                            .child(
                                svg()
                                    .path("icons/close.svg")
                                    .size(sp(11.0))
                                    .text_color(theme.text_muted),
                            ),
                    )
                })
        };

        let sidebar_width = self.effective_sidebar_width(window);
        let resizing = self.sidebar_resizing.is_some();
        let corners = super::client_corner_radii(window);

        div()
            .w(sp(sidebar_width))
            .flex_shrink_0()
            .h_full()
            .relative()
            .bg(theme.sidebar_bg)
            .rounded_tl(corners.top_left)
            .rounded_bl(corners.bottom_left)
            .border_r_1()
            .border_color(if resizing { theme.accent } else { theme.border })
            .flex()
            .flex_col()
            .child(
                div()
                    .h(top_pad)
                    .flex_shrink_0()
                    .on_mouse_down(MouseButton::Left, |event, window, _| {
                        if event.click_count >= 2 {
                            window.zoom_window();
                        } else {
                            window.start_window_move();
                        }
                    }),
            )
            .child(
                div()
                    .id("sidebar-scroll")
                    .flex_1()
                    .overflow_y_scroll()
                    .pb_3()
                    .flex()
                    .flex_col()
                    .gap(sp(2.0))
                    .when(has_places, |d| {
                        d.child(
                            div()
                                .mt_1()
                                .mb_1()
                                .px_4()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_muted)
                                .child(tr("Quick Access")),
                        )
                        .children(
                            places
                                .into_iter()
                                .enumerate()
                                .map(|(i, (icon, label, target))| {
                                    place_row("sb-place", i, icon, label, target, None, cx)
                                }),
                        )
                    })
                    .when(has_bookmarks, |d| {
                        d.when(has_places, |d| {
                            d.child(div().mx_3().my_1p5().h(px(1.0)).bg(theme.subtle_border))
                        })
                        .child(
                            div()
                                .mt_1()
                                .mb_1()
                                .px_4()
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text_muted)
                                .child(tr("Bookmarks")),
                        )
                        .children(bookmarks.into_iter().enumerate().map(|(i, bm)| {
                            let target = PlaceKind::Directory(bm.path.clone());
                            place_row(
                                "sb-bm",
                                i,
                                "icons/bookmark.svg",
                                bm.name,
                                target,
                                Some(bm.path),
                                cx,
                            )
                        }))
                    })
                    .when(!self.volumes.is_empty(), |d| {
                        d.when(has_places || has_bookmarks, |d| {
                            d.child(div().mx_3().my_1p5().h(px(1.0)).bg(theme.subtle_border))
                        })
                        .child(
                                div()
                                    .mt_1()
                                    .mb_1()
                                    .px_4()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_muted)
                                    .child(tr("Locations")),
                            )
                        .children(self.volumes.iter().enumerate().map(|(i, vol)| {
                            let vol_name = vol.name.clone();
                            let Some(mp) = vol.mount_point.clone() else {
                                // Unmounted drive / partition: clicking mounts and opens it.
                                let dev = vol.device.clone().unwrap_or_default();
                                let dev_click = dev.clone();
                                let dev_mid = dev.clone();
                                let dev_ctx = dev;
                                let size_label = (vol.total_bytes > 0)
                                    .then(|| format_size(vol.total_bytes));

                                return div()
                                    .id(("sb-vol-unmounted", i))
                                    .cursor_pointer()
                                    .mx_2()
                                    .px_2p5()
                                    .py(sp(6.0))
                                    .rounded_md()
                                    .border_1()
                                    .border_color(gpui::transparent_black())
                                    .hover(|s| s.bg(theme.hover_bg))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_mouse_down(
                                        MouseButton::Middle,
                                        cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            if !dev_mid.is_empty() {
                                                this.mount_volume_action(dev_mid.clone(), true, cx);
                                            }
                                        }),
                                    )
                                    .on_mouse_down(
                                        MouseButton::Right,
                                        cx.listener(
                                            move |this, event: &gpui::MouseDownEvent, window, cx| {
                                                cx.stop_propagation();
                                                this.focus_handle.focus(window, cx);
                                                if !dev_ctx.is_empty() {
                                                    this.open_unmounted_volume_menu(
                                                        event.position,
                                                        dev_ctx.clone(),
                                                        window,
                                                        cx,
                                                    );
                                                }
                                            },
                                        ),
                                    )
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.focus_handle.focus(window, cx);
                                        if !dev_click.is_empty() {
                                            this.mount_volume_action(dev_click.clone(), false, cx);
                                        }
                                    }))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2p5()
                                            .min_w_0()
                                            .child(
                                                svg()
                                                    .path("icons/drive.svg")
                                                    .size(sp(15.0))
                                                    .flex_shrink_0()
                                                    .text_color(theme.text_muted),
                                            )
                                            .child(
                                                div()
                                                    .text_sm()
                                                    .text_color(theme.text_secondary)
                                                    .truncate()
                                                    .child(vol_name),
                                            ),
                                    )
                                    .when_some(size_label, |d, lbl| {
                                        d.child(
                                            div()
                                                .flex_shrink_0()
                                                .whitespace_nowrap()
                                                .text_xs()
                                                .text_color(theme.text_muted)
                                                .child(lbl),
                                        )
                                    })
                                    .into_any_element();
                            };

                            let target = PlaceKind::Directory(mp.clone());
                            let selected = active_place == &target;
                            let used = vol.total_bytes.saturating_sub(vol.available_bytes);
                            let ratio = if vol.total_bytes > 0 {
                                (used as f32 / vol.total_bytes as f32).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            let free_label =
                                format!("{} {}", format_size(vol.available_bytes), tr("free"));

                            let target_mid = target.clone();
                            let target_ctx = target.clone();
                            let vol_drop_exec = mp.clone();
                            let vol_eject = (mp != std::path::Path::new("/")).then_some(mp);
                            let vol_accent = theme.accent;

                            let vol_row = div()
                                .id(("sb-vol", i))
                                .cursor_pointer()
                                .mx_2()
                                .px_2p5()
                                .py(sp(6.0))
                                .rounded_md()
                                .border_1()
                                .border_color(gpui::transparent_black())
                                .bg(if selected {
                                    theme.active_bg
                                } else {
                                    gpui::transparent_black()
                                })
                                .hover(|s| s.bg(theme.hover_bg))
                                .flex()
                                .flex_col()
                                .gap(sp(4.0))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_mouse_down(
                                    MouseButton::Middle,
                                    cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.open_new_tab(target_mid.clone(), cx);
                                    }),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                                        cx.stop_propagation();
                                        this.focus_handle.focus(window, cx);
                                        this.open_sidebar_menu(
                                            SidebarMenuState {
                                                position: event.position,
                                                place: target_ctx.clone(),
                                                is_bookmark: false,
                                                is_volume: true,
                                                bookmark_name: None,
                                            },
                                            window,
                                            cx,
                                        );
                                    }),
                                )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.focus_handle.focus(window, cx);
                                    this.navigate_to(target.clone(), cx);
                                }));
                            with_folder_drop(
                                vol_row,
                                vol_drop_exec,
                                move |style| style.bg(vol_accent.opacity(0.20)).border_color(vol_accent),
                                cx,
                            )
                            .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_between()
                                        .gap_2()
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap_2p5()
                                                .min_w_0()
                                                .child(
                                                    svg()
                                                        .path("icons/drive.svg")
                                                        .size(sp(15.0))
                                                        .flex_shrink_0()
                                                        .text_color(theme.text_secondary),
                                                )
                                                .child(
                                                    div()
                                                        .text_sm()
                                                        .text_color(theme.text_secondary)
                                                        .truncate()
                                                        .child(vol_name),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex_shrink_0()
                                                .flex()
                                                .items_center()
                                                .gap_1()
                                                .child(
                                                    div()
                                                        .whitespace_nowrap()
                                                        .text_xs()
                                                        .text_color(theme.text_muted)
                                                        .child(free_label),
                                                )
                                                .when_some(vol_eject, |d, eject_path| {
                                                    d.child(
                                                        div()
                                                            .id(("sb-vol-eject", i))
                                                            .cursor_pointer()
                                                            .p(sp(2.0))
                                                            .rounded_sm()
                                                            .hover(|s| s.bg(theme.hover_bg))
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                |_, _, cx| cx.stop_propagation(),
                                                            )
                                                            .on_click(cx.listener(
                                                                move |this, _, _, cx| {
                                                                    this.eject_volume(
                                                                        eject_path.clone(),
                                                                        cx,
                                                                    );
                                                                },
                                                            ))
                                                            .child(
                                                                svg()
                                                                    .path("icons/eject.svg")
                                                                    .size(sp(15.0))
                                                                    .text_color(theme.text_muted),
                                                            ),
                                                    )
                                                }),
                                        ),
                                )
                                .child(
                                    div()
                                        .h(sp(3.0))
                                        .w_full()
                                        .rounded_full()
                                        .bg(theme.text.opacity(0.10))
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(gpui::relative(ratio))
                                                .rounded_full()
                                                .bg(if ratio > 0.9 {
                                                    theme.warning
                                                } else {
                                                    theme.accent
                                                }),
                                        ),
                                )
                                .into_any_element()
                        }))
                    }),
            )
            .child(
                div()
                    .id("sidebar-resize-handle")
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right_0()
                    .w(px(6.0))
                    .cursor(CursorStyle::ResizeLeftRight)
                    .hover(|s| s.bg(theme.accent.opacity(0.28)))
                    .when(resizing, |d| d.bg(theme.accent.opacity(0.40)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            if event.click_count >= 2 {
                                this.reset_sidebar_width(cx);
                            } else {
                                this.sidebar_resizing = Some(SidebarResizeState {
                                    start_x: event.position.x,
                                    start_width: sidebar_width,
                                });
                                cx.notify();
                            }
                        }),
                    ),
            )
    }
}
