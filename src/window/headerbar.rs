use std::path::PathBuf;

use gpui::{
    AnimationExt, AnyElement, Context, Corners, CursorStyle, Decorations, Hsla, MouseButton,
    Pixels, ResizeEdge, Styled, Tiling, Window, WindowButton, div, linear_color_stop,
    linear_gradient, prelude::*, px, rems, svg,
};

use crate::app_state::{AppState, sp, ui_scale};
use crate::config::{ViewKind, home_dir};
use crate::fs_model::{PlaceKind, format_size};
use crate::i18n::tr;

use super::dialogs::{ConfirmKind, ModalDialog};
use super::{FilesWindow, with_folder_drop};

pub(crate) fn client_tiling(window: &Window) -> Option<Tiling> {
    match window.window_decorations() {
        Decorations::Client { tiling } if !window.is_fullscreen() && !window.is_maximized() => {
            Some(tiling)
        }
        _ => None,
    }
}

pub(crate) fn client_corner_radii(window: &Window) -> Corners<Pixels> {
    let zero = px(0.0);
    match client_tiling(window) {
        Some(tiling) => {
            let r = px(12.0);
            Corners {
                top_left: if !tiling.top && !tiling.left { r } else { zero },
                top_right: if !tiling.top && !tiling.right {
                    r
                } else {
                    zero
                },
                bottom_left: if !tiling.bottom && !tiling.left {
                    r
                } else {
                    zero
                },
                bottom_right: if !tiling.bottom && !tiling.right {
                    r
                } else {
                    zero
                },
            }
        }
        None => Corners::all(zero),
    }
}

pub(crate) fn sync_linux_client_corners(window: &mut Window, corners: Corners<Pixels>) {
    #[cfg(target_os = "linux")]
    {
        window.set_client_inset(px(0.0));
        window.set_client_corner_radii(corners);
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (window, corners);
}

pub(crate) fn apply_csd_border_and_radii<E: Styled + FluentBuilder>(
    d: E,
    tiling: Tiling,
    corners: Corners<Pixels>,
    border_col: Hsla,
) -> E {
    d.border_color(border_col)
        .when(!tiling.top, |d| d.border_t_1())
        .when(!tiling.bottom, |d| d.border_b_1())
        .when(!tiling.left, |d| d.border_l_1())
        .when(!tiling.right, |d| d.border_r_1())
        .rounded_tl(corners.top_left)
        .rounded_tr(corners.top_right)
        .rounded_bl(corners.bottom_left)
        .rounded_br(corners.bottom_right)
}

pub(crate) fn render_csd_drag_layer(id: &'static str) -> AnyElement {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .on_mouse_down(MouseButton::Left, |event, window, _| {
            if event.click_count >= 2 {
                window.zoom_window();
            } else {
                window.start_window_move();
            }
        })
        .on_mouse_down(MouseButton::Right, |event, window, _| {
            window.show_window_menu(event.position);
        })
        .into_any_element()
}

pub(crate) fn render_window_control_buttons(
    buttons: &[Option<WindowButton>],
    fg: Hsla,
    hover_bg: Hsla,
    window: &Window,
) -> Vec<AnyElement> {
    let controls = window.window_controls();
    let is_maximized = window.is_maximized();
    let win_icon_size = sp(if cfg!(target_os = "macos") {
        14.0
    } else {
        15.0
    });
    let win_btn = |id: &'static str, icon_path: &'static str| {
        div()
            .id(id)
            .occlude()
            .h(sp(28.0))
            .w(sp(28.0))
            .rounded_md()
            .cursor_pointer()
            .flex()
            .items_center()
            .justify_center()
            .hover(|s| s.bg(hover_bg))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(svg().path(icon_path).size(win_icon_size).text_color(fg))
    };
    let mut out = Vec::new();
    for btn in buttons.iter().flatten() {
        match btn {
            WindowButton::Minimize => {
                if !controls.minimize || !window.is_minimizable() {
                    continue;
                }
                out.push(
                    win_btn("win-ctrl-min", "icons/window-minimize.svg")
                        .on_click(|_, window, _| window.minimize_window())
                        .into_any_element(),
                );
            }
            WindowButton::Maximize => {
                if !controls.maximize || !window.is_resizable() {
                    continue;
                }
                let icon = if is_maximized {
                    "icons/window-restore.svg"
                } else {
                    "icons/window-maximize.svg"
                };
                out.push(
                    win_btn("win-ctrl-max", icon)
                        .on_click(|_, window, _| window.zoom_window())
                        .into_any_element(),
                );
            }
            WindowButton::Close => {
                out.push(
                    win_btn("win-ctrl-close", "icons/close.svg")
                        .on_click(|_, window, _| window.remove_window())
                        .into_any_element(),
                );
            }
        }
    }
    out
}

pub(crate) fn render_resize_handles(tiling: Tiling) -> Vec<AnyElement> {
    let edge_size = px(4.0);
    let corner_size = px(8.0);
    let make_handle = |id: &'static str, edge: ResizeEdge, cursor: CursorStyle| {
        div()
            .id(id)
            .occlude()
            .absolute()
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                window.start_window_resize(edge);
            })
    };
    let mut handles = Vec::new();
    if !tiling.top {
        handles.push(
            make_handle("win-resize-t", ResizeEdge::Top, CursorStyle::ResizeUpDown)
                .top_0()
                .left(corner_size)
                .right(corner_size)
                .h(edge_size)
                .into_any_element(),
        );
    }
    if !tiling.bottom {
        handles.push(
            make_handle(
                "win-resize-b",
                ResizeEdge::Bottom,
                CursorStyle::ResizeUpDown,
            )
            .bottom_0()
            .left(corner_size)
            .right(corner_size)
            .h(edge_size)
            .into_any_element(),
        );
    }
    if !tiling.left {
        handles.push(
            make_handle(
                "win-resize-l",
                ResizeEdge::Left,
                CursorStyle::ResizeLeftRight,
            )
            .left_0()
            .top(corner_size)
            .bottom(corner_size)
            .w(edge_size)
            .into_any_element(),
        );
    }
    if !tiling.right {
        handles.push(
            make_handle(
                "win-resize-r",
                ResizeEdge::Right,
                CursorStyle::ResizeLeftRight,
            )
            .right_0()
            .top(corner_size)
            .bottom(corner_size)
            .w(edge_size)
            .into_any_element(),
        );
    }
    if !tiling.top && !tiling.left {
        handles.push(
            make_handle(
                "win-resize-tl",
                ResizeEdge::TopLeft,
                CursorStyle::ResizeUpLeftDownRight,
            )
            .top_0()
            .left_0()
            .size(corner_size)
            .into_any_element(),
        );
    }
    if !tiling.top && !tiling.right {
        handles.push(
            make_handle(
                "win-resize-tr",
                ResizeEdge::TopRight,
                CursorStyle::ResizeUpRightDownLeft,
            )
            .top_0()
            .right_0()
            .size(corner_size)
            .into_any_element(),
        );
    }
    if !tiling.bottom && !tiling.left {
        handles.push(
            make_handle(
                "win-resize-bl",
                ResizeEdge::BottomLeft,
                CursorStyle::ResizeUpRightDownLeft,
            )
            .bottom_0()
            .left_0()
            .size(corner_size)
            .into_any_element(),
        );
    }
    if !tiling.bottom && !tiling.right {
        handles.push(
            make_handle(
                "win-resize-br",
                ResizeEdge::BottomRight,
                CursorStyle::ResizeUpLeftDownRight,
            )
            .bottom_0()
            .right_0()
            .size(corner_size)
            .into_any_element(),
        );
    }
    handles
}

fn blend_hsla(base: Hsla, overlay: Hsla) -> Hsla {
    let b = base.to_rgb();
    let o = overlay.to_rgb();
    let a = o.a;
    gpui::Rgba {
        r: b.r * (1.0 - a) + o.r * a,
        g: b.g * (1.0 - a) + o.g * a,
        b: b.b * (1.0 - a) + o.b * a,
        a: 1.0,
    }
    .into()
}

impl FilesWindow {
    pub(super) fn render_headerbar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = &self.theme;
        let can_back = !self.active().back_stack.is_empty();
        let can_forward = !self.active().forward_stack.is_empty();
        let active_view = self
            .active()
            .effective_view(&cx.global::<AppState>().settings);
        let search_open = self.active().search_open;
        let decorations = window.window_decorations();
        let button_layout =
            if matches!(decorations, Decorations::Client { .. }) && !window.is_fullscreen() {
                cx.button_layout()
            } else {
                None
            };
        let sidebar_visible = self.effective_sidebar_visible(window);
        #[cfg(target_os = "macos")]
        let mac_left_pad = if !sidebar_visible && !window.is_fullscreen() {
            px(78.0)
        } else {
            px(10.0)
        };
        #[cfg(not(target_os = "macos"))]
        let mac_left_pad = px(10.0);

        let is_mac = cfg!(target_os = "macos");
        let hdr_btn_size = sp(if is_mac { 32.0 } else { 30.0 });
        let hdr_icon_size = sp(if is_mac { 20.0 } else { 18.0 });
        let toggle_btn_w = sp(if is_mac { 30.0 } else { 28.0 });
        let toggle_btn_h = sp(if is_mac { 28.0 } else { 26.0 });
        let toggle_icon_size = sp(if is_mac { 18.0 } else { 16.0 });

        let icon_btn = |id: &'static str, icon: &'static str, active: bool, enabled: bool| {
            div()
                .id(id)
                .occlude()
                .w(hdr_btn_size)
                .h(hdr_btn_size)
                .rounded_md()
                .flex()
                .items_center()
                .justify_center()
                .when(enabled, |d| {
                    d.cursor_pointer().hover(|s| s.bg(theme.hover_bg))
                })
                .when(active, |d| d.bg(theme.active_bg))
                .child(svg().path(icon).size(hdr_icon_size).text_color(if enabled {
                    theme.text
                } else {
                    theme.text_muted.opacity(0.45)
                }))
        };

        let path_widget = if self.location_editing {
            div()
                .id("location-input-wrap")
                .flex_1()
                .min_w_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(self.location_input.clone())
                .into_any_element()
        } else {
            self.render_pathbar(cx).into_any_element()
        };

        let corners = client_corner_radii(window);
        let hdr_tl = if sidebar_visible {
            px(0.0)
        } else {
            corners.top_left
        };

        let mut bar = div()
            .id("headerbar")
            .h(sp(46.0))
            .pl(mac_left_pad)
            .pr_2p5()
            .bg(theme.headerbar_bg)
            .rounded_tl(hdr_tl)
            .rounded_tr(corners.top_right)
            .border_b_1()
            .border_color(theme.border)
            .flex()
            .items_center()
            .gap_2()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    let input_focused =
                        this.location_input.read(cx).focus_handle.is_focused(window)
                            || this.search_input.read(cx).focus_handle.is_focused(window);
                    if input_focused {
                        return;
                    }
                    if event.click_count >= 2 {
                        window.zoom_window();
                    } else {
                        window.start_window_move();
                    }
                }),
            )
            .on_mouse_down(MouseButton::Right, |event, window, _| {
                window.show_window_menu(event.position);
            });

        if let Some(ref layout) = button_layout
            && !layout.left.is_empty()
        {
            bar = bar.child(div().flex().items_center().gap_1().children(
                render_window_control_buttons(&layout.left, theme.text, theme.hover_bg, window),
            ));
        }

        bar = bar
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        icon_btn("btn-sidebar", "icons/sidebar.svg", false, true)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_sidebar(window, cx);
                            })),
                    )
                    .child(
                        icon_btn("btn-back", "icons/back.svg", false, can_back)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| this.go_back(cx))),
                    )
                    .child(
                        icon_btn("btn-forward", "icons/forward.svg", false, can_forward)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| this.go_forward(cx))),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .child(path_widget)
                    .child(
                        icon_btn("btn-search", "icons/search.svg", search_open, true)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_search(window, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .rounded_md()
                            .bg(theme.text.opacity(0.06))
                            .p(sp(2.0))
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .id("btn-view-grid")
                                    .occlude()
                                    .cursor_pointer()
                                    .w(toggle_btn_w)
                                    .h(toggle_btn_h)
                                    .rounded(sp(4.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(active_view == ViewKind::Grid, |d| {
                                        d.bg(theme.elevated_bg).shadow_sm()
                                    })
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_mut().view_override = Some(ViewKind::Grid);
                                        cx.notify();
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/view-grid.svg")
                                            .size(toggle_icon_size)
                                            .text_color(theme.text),
                                    ),
                            )
                            .child(
                                div()
                                    .id("btn-view-list")
                                    .occlude()
                                    .cursor_pointer()
                                    .w(toggle_btn_w)
                                    .h(toggle_btn_h)
                                    .rounded(sp(4.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(active_view == ViewKind::List, |d| {
                                        d.bg(theme.elevated_bg).shadow_sm()
                                    })
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation();
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.active_mut().view_override = Some(ViewKind::List);
                                        cx.notify();
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/view-list.svg")
                                            .size(toggle_icon_size)
                                            .text_color(theme.text),
                                    ),
                            ),
                    )
                    .child(
                        icon_btn("btn-sort-menu", "icons/chevron-down.svg", false, true)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                                let scale = ui_scale(window);
                                let anchor_x = (event.position().x + px(14.0 * scale))
                                    .min(window.viewport_size().width - px(10.0 * scale));
                                this.open_sort_menu(
                                    gpui::point(anchor_x, px(46.0 * scale)),
                                    window,
                                    cx,
                                );
                            })),
                    )
                    .child(
                        icon_btn("btn-new-tab", "icons/tab-new.svg", false, true)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|this, _, _, cx| {
                                let place = this.active().place.clone();
                                this.open_new_tab(place, cx);
                            })),
                    )
                    .child(
                        icon_btn("btn-main-menu", "icons/menu.svg", false, true)
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(
                                |this, _event: &gpui::ClickEvent, window, cx| {
                                    let scale = ui_scale(window);
                                    let anchor_x = window.viewport_size().width - px(10.0 * scale);
                                    this.open_main_menu(
                                        gpui::point(anchor_x, px(46.0 * scale)),
                                        window,
                                        cx,
                                    );
                                },
                            )),
                    ),
            );

        if let Some(ref layout) = button_layout
            && !layout.right.is_empty()
        {
            bar = bar.child(div().flex().items_center().gap_1().children(
                render_window_control_buttons(&layout.right, theme.text, theme.hover_bg, window),
            ));
        }

        bar
    }

    fn render_pathbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let place = self.active().place.clone();
        let home = home_dir();

        let segments: Vec<(String, PlaceKind, &'static str)> = match &place {
            PlaceKind::Recent => vec![(
                tr("Recent").to_string(),
                PlaceKind::Recent,
                "icons/recent.svg",
            )],
            PlaceKind::Starred => vec![(
                tr("Starred").to_string(),
                PlaceKind::Starred,
                "icons/star-filled.svg",
            )],
            PlaceKind::Trash => {
                vec![(tr("Trash").to_string(), PlaceKind::Trash, "icons/trash.svg")]
            }
            PlaceKind::Directory(path) => {
                let mut segs = Vec::new();
                if let Ok(rel) = path.strip_prefix(&home) {
                    segs.push((
                        tr("Home").to_string(),
                        PlaceKind::Directory(home.clone()),
                        "icons/home.svg",
                    ));
                    let mut cur = home.clone();
                    for comp in rel.components() {
                        cur = cur.join(comp.as_os_str());
                        segs.push((
                            comp.as_os_str().to_string_lossy().into_owned(),
                            PlaceKind::Directory(cur.clone()),
                            "icons/folder.svg",
                        ));
                    }
                } else {
                    let mut cur = PathBuf::new();
                    for comp in path.components() {
                        cur.push(comp.as_os_str());
                        let label = match comp {
                            std::path::Component::RootDir => "/".to_string(),
                            _ => comp.as_os_str().to_string_lossy().into_owned(),
                        };
                        segs.push((label, PlaceKind::Directory(cur.clone()), "icons/drive.svg"));
                    }
                }
                segs
            }
        };

        let pathbar_h = sp(32.0);
        let pathbar_bg = blend_hsla(theme.headerbar_bg, theme.text.opacity(0.055));
        let seg_count = segments.len();
        let track_w_cell = self.pathbar_track_w.clone();
        let track_w_check = self.pathbar_track_w.clone();
        let prev_overflows = self.pathbar_overflows;
        let weak_win = cx.weak_entity();

        let track = div()
            .min_w_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_start()
            .gap_1()
            .children(
                segments
                    .into_iter()
                    .enumerate()
                    .map(|(i, (label, target, icon))| {
                        let is_last = i + 1 == seg_count;
                        let drop_dir = match &target {
                            PlaceKind::Directory(d) if !is_last => Some(d.clone()),
                            _ => None,
                        };
                        let target_ctx = target.clone();
                        let seg_accent = theme.accent;
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap_1()
                            .when(i > 0, |d| {
                                d.child(
                                    svg()
                                        .path("icons/chevron-right.svg")
                                        .size(sp(11.0))
                                        .text_color(theme.text_muted),
                                )
                            })
                            .child(
                                div()
                                    .id(("path-seg", i))
                                    .cursor_pointer()
                                    .px_1p5()
                                    .py(sp(3.0))
                                    .rounded_sm()
                                    .border_1()
                                    .border_color(gpui::transparent_black())
                                    .hover(|s| s.bg(theme.hover_bg))
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(
                                            move |this,
                                                  event: &gpui::MouseDownEvent,
                                                  window,
                                                  cx| {
                                                cx.stop_propagation();
                                                if is_last {
                                                    if event.click_count >= 2 {
                                                        this.pathbar_drag_start = None;
                                                        this.location_editing = true;
                                                        this.sync_location_input_text(cx);
                                                        this.location_input.update(
                                                            cx,
                                                            |inp, cx| {
                                                                inp.select_all(cx);
                                                                inp.focus_handle.focus(window, cx);
                                                            },
                                                        );
                                                        cx.notify();
                                                    } else {
                                                        this.pathbar_drag_start =
                                                            Some(event.position);
                                                    }
                                                }
                                            },
                                        ),
                                    )
                                    .on_mouse_down(
                                        MouseButton::Right,
                                        cx.listener(
                                            move |this,
                                                  event: &gpui::MouseDownEvent,
                                                  window,
                                                  cx| {
                                                cx.stop_propagation();
                                                this.focus_handle.focus(window, cx);
                                                this.open_pathbar_menu(
                                                    target_ctx.clone(),
                                                    is_last,
                                                    event.position,
                                                    window,
                                                    cx,
                                                );
                                            },
                                        ),
                                    )
                                    .when(!is_last, |d| {
                                        d.on_click(cx.listener(move |this, _, _, cx| {
                                            this.navigate_to(target.clone(), cx);
                                        }))
                                    })
                                    .when_some(drop_dir, |d, dir| {
                                        with_folder_drop(
                                            d,
                                            dir,
                                            move |style| {
                                                style
                                                    .bg(seg_accent.opacity(0.20))
                                                    .border_color(seg_accent)
                                            },
                                            cx,
                                        )
                                    })
                                    .when(i == 0, |d| {
                                        d.child(svg().path(icon).size(sp(13.0)).text_color(
                                            if is_last {
                                                theme.text
                                            } else {
                                                theme.text_secondary
                                            },
                                        ))
                                    })
                                    .child(
                                        div()
                                            .text_size(rems(13.0 / 16.0))
                                            .font_weight(if is_last {
                                                gpui::FontWeight::SEMIBOLD
                                            } else {
                                                gpui::FontWeight::NORMAL
                                            })
                                            .text_color(if is_last {
                                                theme.text
                                            } else {
                                                theme.text_secondary
                                            })
                                            .child(label),
                                    ),
                            )
                    }),
            );

        div()
            .id("pathbar")
            .flex_1()
            .min_w_0()
            .h(pathbar_h)
            .px_2()
            .rounded_md()
            .bg(pathbar_bg)
            .border_1()
            .border_color(theme.subtle_border)
            .flex()
            .items_center()
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    if event.click_count >= 2 {
                        this.pathbar_drag_start = None;
                        this.location_editing = true;
                        this.sync_location_input_text(cx);
                        this.location_input.update(cx, |inp, cx| {
                            inp.select_all(cx);
                            inp.focus_handle.focus(window, cx);
                        });
                        cx.notify();
                    } else {
                        this.pathbar_drag_start = Some(event.position);
                    }
                }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .on_children_prepainted(move |bounds, _, cx| {
                        let Some(clip_bounds) = bounds.first() else {
                            return;
                        };
                        let overflows = track_w_check.get() > clip_bounds.size.width + px(1.0);
                        if overflows != prev_overflows {
                            let weak = weak_win.clone();
                            cx.defer(move |cx| {
                                let _ = weak.update(cx, |this, cx| {
                                    if this.pathbar_overflows != overflows {
                                        this.pathbar_overflows = overflows;
                                        cx.notify();
                                    }
                                });
                            });
                        }
                    })
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .overflow_hidden()
                            .flex()
                            .items_center()
                            .justify_end()
                            .on_children_prepainted(move |bounds, _, _| {
                                if let Some(track_bounds) = bounds.first() {
                                    track_w_cell.set(track_bounds.size.width);
                                }
                            })
                            .child(track)
                            .when(self.pathbar_overflows, |d| {
                                d.child(
                                    div().absolute().top_0().bottom_0().left_0().w(sp(28.0)).bg(
                                        linear_gradient(
                                            90.0,
                                            linear_color_stop(pathbar_bg, 0.0),
                                            linear_color_stop(pathbar_bg.opacity(0.0), 1.0),
                                        ),
                                    ),
                                )
                            }),
                    ),
            )
    }

    pub(super) fn render_tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        div()
            .h(sp(32.0))
            .px_2()
            .bg(theme.headerbar_bg)
            .border_b_1()
            .border_color(theme.border)
            .flex()
            .items_center()
            .gap_1()
            .children(self.tabs.iter().enumerate().map(|(i, tab)| {
                let active = i == self.active_tab;
                div()
                    .id(("tab-item", i))
                    .group("tab-item")
                    .cursor_pointer()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .h(sp(26.0))
                    .px_2p5()
                    .rounded_md()
                    .bg(if active {
                        theme.view_bg
                    } else {
                        gpui::transparent_black()
                    })
                    .when(active, |d| d.border_1().border_color(theme.border))
                    .hover(|s| {
                        s.bg(if active {
                            theme.view_bg
                        } else {
                            theme.hover_bg
                        })
                    })
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| this.switch_tab(i, cx)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .font_weight(if active {
                                gpui::FontWeight::SEMIBOLD
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(if active {
                                theme.text
                            } else {
                                theme.text_secondary
                            })
                            .truncate()
                            .child(tab.title()),
                    )
                    .child(
                        div()
                            .id(("tab-close", i))
                            .flex_shrink_0()
                            .p(sp(2.0))
                            .rounded_sm()
                            .hover(|s| s.bg(theme.hover_bg))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.close_tab(i, window, cx);
                            }))
                            .child(
                                svg()
                                    .path("icons/close.svg")
                                    .size(sp(11.0))
                                    .text_color(theme.text_muted),
                            ),
                    )
            }))
    }

    pub(super) fn render_search_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let is_loading = self.active().loading;
        div()
            .h(sp(40.0))
            .px_3()
            .bg(theme.headerbar_bg)
            .border_b_1()
            .border_color(theme.border)
            .flex()
            .items_center()
            .gap_2()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                svg()
                    .path("icons/search.svg")
                    .size(sp(14.0))
                    .text_color(theme.text_muted),
            )
            .child(div().flex_1().child(self.search_input.clone()))
            .when(is_loading, |d| {
                d.child(
                    svg()
                        .path("icons/spinner.svg")
                        .size(sp(14.0))
                        .text_color(theme.accent)
                        .with_animation(
                            "search-bar-spinner",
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
            })
            .child(
                div()
                    .id("btn-close-search")
                    .cursor_pointer()
                    .p_1()
                    .rounded_md()
                    .hover(|s| s.bg(theme.hover_bg))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_search(window, cx);
                    }))
                    .child(
                        svg()
                            .path("icons/close.svg")
                            .size(sp(14.0))
                            .text_color(theme.text_secondary),
                    ),
            )
    }

    pub(super) fn render_trash_banner(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let has_items = !self.active().visible_entries.is_empty();
        let has_sel = !self.active().selected_paths.is_empty();
        div()
            .h(sp(40.0))
            .px_4()
            .bg(theme.card_bg)
            .border_b_1()
            .border_color(theme.border)
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_xs()
                    .text_color(theme.text_secondary)
                    .child(tr("Items in Trash can be restored or permanently deleted.")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(has_sel, |d| {
                        d.child(
                            div()
                                .id("btn-restore-trash")
                                .cursor_pointer()
                                .px_2p5()
                                .py(sp(4.0))
                                .rounded_md()
                                .bg(theme.elevated_bg)
                                .border_1()
                                .border_color(theme.border)
                                .hover(|s| s.bg(theme.hover_bg))
                                .text_xs()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.restore_selected_from_trash(cx);
                                }))
                                .child(tr("Restore")),
                        )
                    })
                    .when(has_items, |d| {
                        d.child(
                            div()
                                .id("btn-empty-trash")
                                .cursor_pointer()
                                .px_2p5()
                                .py(sp(4.0))
                                .rounded_md()
                                .bg(theme.danger)
                                .text_color(gpui::white())
                                .text_xs()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal =
                                        Some(ModalDialog::Confirm(ConfirmKind::EmptyTrash));
                                    cx.notify();
                                }))
                                .child(tr("Empty Trash…")),
                        )
                    }),
            )
    }

    pub(super) fn render_status_bar(
        &self,
        window: &Window,
        _cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let corners = client_corner_radii(window);
        let sb_bl = if self.effective_sidebar_visible(window) {
            px(0.0)
        } else {
            corners.bottom_left
        };
        let theme = &self.theme;
        let tab = self.active();
        let total = tab.visible_entries.len();
        let selected = tab.selected_entries();

        let text = if selected.is_empty() {
            if tab.loading {
                tr("Loading…").to_string()
            } else {
                format!("{} {}", total, tr("items"))
            }
        } else if selected.len() == 1 {
            let e = &selected[0];
            if e.is_dir {
                format!("\"{}\" — {}", e.name, tr("Folder"))
            } else {
                format!("\"{}\" ({})", e.name, format_size(e.size))
            }
        } else {
            let has_files = selected.iter().any(|e| !e.is_dir);
            if has_files {
                let sum: u64 = selected.iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
                format!(
                    "{} {} ({})",
                    selected.len(),
                    tr("selected"),
                    format_size(sum)
                )
            } else {
                format!("{} {}", selected.len(), tr("selected"))
            }
        };

        div()
            .h(sp(24.0))
            .w_full()
            .px_3()
            .bg(theme.headerbar_bg)
            .rounded_bl(sb_bl)
            .rounded_br(corners.bottom_right)
            .border_t_1()
            .border_color(theme.border)
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .text_color(theme.text_muted)
            .child(text)
    }
}
