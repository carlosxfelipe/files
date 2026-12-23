use std::path::PathBuf;

use gpui::{Context, Pixels, Point, Window};

use crate::app_state::{
    AppState, notify_all_windows_settings, notify_all_windows_user_data, open_about_window,
    open_help_window, open_preferences_window, open_shortcuts_window, spawn_new_window,
};
use crate::config::{SortBy, ViewKind, home_dir};
use crate::fs_model::PlaceKind;
use crate::fs_ops::{ClipboardMode, is_protected_system_path, open_in_terminal};
use crate::i18n::tr;

use super::dialogs::{ConfirmKind, ModalDialog};
use super::{FilesWindow, SidebarMenuState};

type MenuCallback = Box<dyn FnOnce(&mut FilesWindow, &mut Window, &mut Context<FilesWindow>)>;

enum MenuSpecItem {
    Action {
        #[allow(dead_code)]
        id: &'static str,
        label: &'static str,
        #[allow(dead_code)]
        shortcut: &'static str,
        #[allow(dead_code)]
        mac_key: &'static str,
        #[allow(dead_code)]
        mac_cmd: bool,
        #[allow(dead_code)]
        mac_shift: bool,
        checked: Option<bool>,
        #[allow(dead_code)]
        radio: bool,
        enabled: bool,
        #[allow(dead_code)]
        danger: bool,
        callback: MenuCallback,
    },
    Submenu {
        #[allow(dead_code)]
        id: &'static str,
        label: &'static str,
        items: Vec<MenuSpecItem>,
    },
    Divider,
    Header(&'static str),
}

impl MenuSpecItem {
    fn submenu(id: &'static str, label: &'static str, items: Vec<MenuSpecItem>) -> Self {
        Self::Submenu { id, label, items }
    }
    #[allow(clippy::too_many_arguments)]
    fn action(
        id: &'static str,
        label: &'static str,
        shortcut: &'static str,
        mac_key: &'static str,
        mac_cmd: bool,
        mac_shift: bool,
        checked: Option<bool>,
        enabled: bool,
        danger: bool,
        callback: impl FnOnce(&mut FilesWindow, &mut Window, &mut Context<FilesWindow>) + 'static,
    ) -> Self {
        Self::Action {
            id,
            label,
            shortcut,
            mac_key,
            mac_cmd,
            mac_shift,
            checked,
            radio: false,
            enabled,
            danger,
            callback: Box::new(callback),
        }
    }

    fn radio(
        id: &'static str,
        label: &'static str,
        selected: bool,
        callback: impl FnOnce(&mut FilesWindow, &mut Window, &mut Context<FilesWindow>) + 'static,
    ) -> Self {
        Self::Action {
            id,
            label,
            shortcut: "",
            mac_key: "",
            mac_cmd: false,
            mac_shift: false,
            checked: Some(selected),
            radio: true,
            enabled: true,
            danger: false,
            callback: Box::new(callback),
        }
    }
}

#[cfg(target_os = "macos")]
mod macos_menu {
    use std::cell::Cell;
    use std::sync::OnceLock;

    use gpui::{Context, Pixels, Point, Window};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, ClassBuilder, Sel};
    use objc2::{MainThreadMarker, class, msg_send, sel};
    use objc2_app_kit::{
        NSControlStateValueOff, NSControlStateValueOn, NSEventModifierFlags, NSImage, NSMenu,
        NSMenuItem, NSView,
    };
    use objc2_foundation::{NSPoint, NSString};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    use super::{FilesWindow, MenuSpecItem};

    thread_local! {
        static CLICKED_TAG: Cell<Option<isize>> = const { Cell::new(None) };
    }

    static TARGET_CLASS: OnceLock<&'static AnyClass> = OnceLock::new();

    fn target_class() -> &'static AnyClass {
        TARGET_CLASS.get_or_init(|| {
            let mut builder = ClassBuilder::new(c"FilesNativeMenuTarget", class!(NSObject))
                .expect("FilesNativeMenuTarget class already registered");
            unsafe {
                builder.add_method(
                    sel!(menuItemClicked:),
                    on_menu_item_clicked as extern "C" fn(_, Sel, *mut AnyObject),
                );
            }
            builder.register()
        })
    }

    extern "C" fn on_menu_item_clicked(_this: &AnyObject, _cmd: Sel, sender: *mut AnyObject) {
        if sender.is_null() {
            return;
        }
        let tag: isize = unsafe { msg_send![sender, tag] };
        CLICKED_TAG.with(|c| c.set(Some(tag)));
    }

    fn sf_symbol_for_menu_id(id: &str) -> Option<&'static str> {
        match id {
            "ctx-bg-new-folder" => Some("folder.badge.plus"),
            "ctx-bg-new-doc" => Some("doc.badge.plus"),
            "ctx-bg-term" | "ctx-open-term" | "sb-ctx-term" => Some("terminal"),
            "ctx-bg-paste" | "ctx-paste-into" => Some("doc.on.clipboard"),
            "ctx-bg-sel-all" => Some("checkmark.square"),
            "ctx-bg-empty-trash" | "sb-ctx-trash-empty" => Some("trash.slash"),
            "ctx-open" | "sb-ctx-open" => Some("arrow.up.right.square"),
            "ctx-open-tab" | "sb-ctx-new-tab" | "sb-ctx-mount-tab" | "pb-open-tab"
            | "mm-new-tab" => Some("plus.square.on.square"),
            "ctx-open-win" | "sb-ctx-new-win" | "pb-open-win" | "mm-new-win" => {
                Some("macwindow.badge.plus")
            }
            "ctx-cut" => Some("scissors"),
            "ctx-copy" => Some("doc.on.doc"),
            "ctx-compress" => Some("archivebox"),
            "ctx-rename" | "sb-ctx-bm-rename" => Some("pencil"),
            "ctx-star" => Some("star"),
            "ctx-bookmark" | "pb-bookmark" => Some("bookmark"),
            "ctx-unbookmark" | "pb-unbookmark" | "sb-ctx-bm-remove" => Some("bookmark.slash"),
            "ctx-trash" => Some("trash"),
            "ctx-del-perm" => Some("xmark.bin"),
            "ctx-restore" | "mm-undo" => Some("arrow.uturn.backward"),
            "mm-redo" => Some("arrow.uturn.forward"),
            "ctx-props" | "ctx-bg-props" | "sb-ctx-props" | "pb-props" | "mm-about" => {
                Some("info.circle")
            }
            "sb-ctx-eject" => Some("eject"),
            "sb-ctx-mount" => Some("externaldrive.badge.plus"),
            "mm-prefs" | "sb-ctx-recent-prefs" | "sb-ctx-trash-prefs" => Some("gearshape"),
            "mm-shortcuts" => Some("keyboard"),
            "mm-help" => Some("questionmark.circle"),
            "view-zoom-in" => Some("plus.magnifyingglass"),
            "view-zoom-out" => Some("minus.magnifyingglass"),
            "sort-visible-cols" => Some("tablecells"),
            _ => None,
        }
    }

    pub(super) fn show_native_menu(
        position: Point<Pixels>,
        align_right: bool,
        items: Vec<MenuSpecItem>,
        _this: &mut FilesWindow,
        window: &mut Window,
        cx: &mut Context<FilesWindow>,
    ) {
        let Ok(handle) = window.window_handle() else {
            return;
        };
        let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
            return;
        };
        // SAFETY: GPUI's AppKitWindowHandle.ns_view points to a valid NSView on the main thread.
        let Some(ns_view_retained) =
            (unsafe { Retained::retain(appkit.ns_view.as_ptr().cast::<NSView>()) })
        else {
            return;
        };
        let ns_view: &NSView = &ns_view_retained;
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };

        let target: Retained<AnyObject> = unsafe { msg_send![target_class(), new] };
        let menu = NSMenu::new(mtm);
        menu.setAutoenablesItems(false);

        let mut callbacks: Vec<Option<super::MenuCallback>> = Vec::with_capacity(items.len());

        fn populate_ns_menu(
            mtm: MainThreadMarker,
            menu: &NSMenu,
            items: Vec<MenuSpecItem>,
            target: &AnyObject,
            callbacks: &mut Vec<Option<super::MenuCallback>>,
        ) {
            for item_spec in items {
                match item_spec {
                    MenuSpecItem::Divider => {
                        menu.addItem(&NSMenuItem::separatorItem(mtm));
                    }
                    MenuSpecItem::Header(title) => {
                        let ns_item = unsafe {
                            NSMenuItem::initWithTitle_action_keyEquivalent(
                                mtm.alloc(),
                                &NSString::from_str(title),
                                None,
                                &NSString::from_str(""),
                            )
                        };
                        ns_item.setEnabled(false);
                        menu.addItem(&ns_item);
                    }
                    MenuSpecItem::Submenu { label, items, .. } => {
                        let ns_item = unsafe {
                            NSMenuItem::initWithTitle_action_keyEquivalent(
                                mtm.alloc(),
                                &NSString::from_str(label),
                                None,
                                &NSString::from_str(""),
                            )
                        };
                        let sub = NSMenu::new(mtm);
                        sub.setAutoenablesItems(false);
                        populate_ns_menu(mtm, &sub, items, target, callbacks);
                        ns_item.setSubmenu(Some(&sub));
                        menu.addItem(&ns_item);
                    }
                    MenuSpecItem::Action {
                        id,
                        label,
                        mac_key,
                        mac_cmd,
                        mac_shift,
                        checked,
                        enabled,
                        callback,
                        ..
                    } => {
                        let tag = callbacks.len() as isize;
                        callbacks.push(Some(callback));

                        let ns_item = unsafe {
                            NSMenuItem::initWithTitle_action_keyEquivalent(
                                mtm.alloc(),
                                &NSString::from_str(label),
                                Some(sel!(menuItemClicked:)),
                                &NSString::from_str(mac_key),
                            )
                        };
                        if !mac_key.is_empty() {
                            let mut flags = NSEventModifierFlags::empty();
                            if mac_cmd {
                                flags |= NSEventModifierFlags::Command;
                            }
                            if mac_shift {
                                flags |= NSEventModifierFlags::Shift;
                            }
                            ns_item.setKeyEquivalentModifierMask(flags);
                        }
                        unsafe { ns_item.setTarget(Some(target)) };
                        ns_item.setTag(tag);
                        ns_item.setEnabled(enabled);
                        if let Some(is_checked) = checked {
                            ns_item.setState(if is_checked {
                                NSControlStateValueOn
                            } else {
                                NSControlStateValueOff
                            });
                        } else if let Some(sym) = sf_symbol_for_menu_id(id)
                            && let Some(img) =
                                NSImage::imageWithSystemSymbolName_accessibilityDescription(
                                    &NSString::from_str(sym),
                                    None,
                                )
                        {
                            ns_item.setImage(Some(&img));
                            unsafe {
                                let responds: bool = msg_send![
                                    &*ns_item,
                                    respondsToSelector: sel!(setPreferredImageVisibility:)
                                ];
                                if responds {
                                    // NSMenuItemImageVisibilityVisible = 1 (required on macOS 26+/Tahoe).
                                    let _: () =
                                        msg_send![&*ns_item, setPreferredImageVisibility: 1isize];
                                }
                            }
                        }
                        menu.addItem(&ns_item);
                    }
                }
            }
        }

        populate_ns_menu(mtm, &menu, items, &target, &mut callbacks);

        let bounds = ns_view.bounds();
        let mut x = f64::from(f32::from(position.x));
        if align_right {
            let menu_w = menu.size().width;
            x = (x - menu_w).max(8.0);
        }
        let raw_y = f64::from(f32::from(position.y));
        let y = if ns_view.isFlipped() {
            raw_y
        } else {
            bounds.size.height - raw_y
        };
        let ns_point = NSPoint::new(x, y);

        let entity = cx.entity();
        window
            .spawn(cx, async move |async_win| {
                CLICKED_TAG.with(|c| c.set(None));
                let _ = menu.popUpMenuPositioningItem_atLocation_inView(
                    None,
                    ns_point,
                    Some(&ns_view_retained),
                );
                let clicked = CLICKED_TAG.with(|c| c.take());
                drop(target);

                if let Some(idx) = clicked.and_then(|t| usize::try_from(t).ok())
                    && let Some(slot) = callbacks.get_mut(idx)
                    && let Some(cb) = slot.take()
                {
                    let _ = async_win.update(|window, cx| {
                        let _ = entity.update(cx, |this, cx| {
                            cb(this, window, cx);
                            cx.notify();
                        });
                    });
                }
            })
            .detach();
    }
}

#[cfg(not(target_os = "macos"))]
pub(super) struct PopupMenuState {
    position: Point<Pixels>,
    align_right: bool,
    items: Vec<MenuSpecItem>,
    pub(super) submenu_path: Vec<usize>,
}

#[cfg(not(target_os = "macos"))]
fn active_menu_page<'a>(
    items: &'a [MenuSpecItem],
    path: &[usize],
) -> (Option<&'static str>, &'a [MenuSpecItem]) {
    let mut current = items;
    let mut title = None;
    for &idx in path {
        if let Some(MenuSpecItem::Submenu {
            label, items: sub, ..
        }) = current.get(idx)
        {
            title = Some(*label);
            current = sub;
        } else {
            break;
        }
    }
    (title, current)
}

#[cfg(not(target_os = "macos"))]
fn take_action_callback(
    items: &mut [MenuSpecItem],
    path: &[usize],
    action_idx: usize,
) -> Option<MenuCallback> {
    let mut current = items;
    for &idx in path {
        if let Some(MenuSpecItem::Submenu { items: sub, .. }) = current.get_mut(idx) {
            current = sub;
        } else {
            return None;
        }
    }
    if let Some(MenuSpecItem::Action { callback, .. }) = current
        .get_mut(action_idx)
        .map(|slot| std::mem::replace(slot, MenuSpecItem::Divider))
    {
        Some(callback)
    } else {
        None
    }
}

#[cfg(not(target_os = "macos"))]
fn format_linux_shortcut(raw: &str) -> String {
    if raw.is_empty() {
        return String::new();
    }
    if raw == "⌘⌫" {
        return "Delete".to_string();
    }
    if raw == "↵" {
        return "Return".to_string();
    }
    let has_cmd = raw.contains('⌘');
    let has_shift = raw.contains('⇧');
    if !has_cmd && !has_shift {
        return raw.to_string();
    }
    let rest: String = raw.chars().filter(|&c| c != '⌘' && c != '⇧').collect();
    let key = match rest.as_str() {
        "⌫" => "Backspace",
        "Del" => "Delete",
        "↵" => "Return",
        "/" => "?",
        other => other,
    };
    let mut parts = Vec::new();
    if has_cmd {
        parts.push("Ctrl");
    }
    if has_shift {
        parts.push("Shift");
    }
    if !key.is_empty() {
        parts.push(key);
    }
    parts.join("+")
}

fn show_menu(
    position: Point<Pixels>,
    align_right: bool,
    items: Vec<MenuSpecItem>,
    this: &mut FilesWindow,
    window: &mut Window,
    cx: &mut Context<FilesWindow>,
) {
    #[cfg(target_os = "macos")]
    macos_menu::show_native_menu(position, align_right, items, this, window, cx);

    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        this.popup_menu = Some(PopupMenuState {
            position,
            align_right,
            items,
            submenu_path: Vec::new(),
        });
        cx.notify();
    }
}

impl FilesWindow {
    #[cfg(not(target_os = "macos"))]
    pub(super) fn render_popup_menu(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        use crate::app_state::{sp, ui_scale};
        use gpui::{MouseButton, div, prelude::*, px, svg};

        let menu = self.popup_menu.as_ref()?;
        let theme = &self.theme;
        let scale = ui_scale(window);
        let viewport = window.viewport_size();
        let vw: f32 = viewport.width / px(1.0);
        let vh: f32 = viewport.height / px(1.0);

        let (submenu_title, page_items) = active_menu_page(&menu.items, &menu.submenu_path);

        let has_any_check = page_items.iter().any(|m| {
            matches!(
                m,
                MenuSpecItem::Action {
                    checked: Some(_),
                    ..
                }
            )
        });

        let text_sys = window.text_system();
        let base_font = window.text_style().font();
        let label_font_size = px(14.0 * scale);
        let shortcut_font_size = px(12.0 * scale);
        let measure_px = |text: &str, font_size: Pixels| -> f32 {
            if text.is_empty() {
                return 0.0;
            }
            let run = gpui::TextRun {
                len: text.len(),
                font: base_font.clone(),
                color: gpui::black(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            f32::from(
                text_sys
                    .shape_line(text.to_string().into(), font_size, &[run], None)
                    .width,
            )
        };

        let mut required_w_px: f32 = 240.0 * scale;
        let mut measure_slice = |items_slice: &[MenuSpecItem], header_title: Option<&str>| {
            let slice_has_check = items_slice.iter().any(|m| {
                matches!(
                    m,
                    MenuSpecItem::Action {
                        checked: Some(_),
                        ..
                    }
                )
            });
            let check_w = if slice_has_check { 22.0 * scale } else { 0.0 };
            if let Some(title) = header_title {
                let w = 68.0 * scale + measure_px(title, label_font_size);
                required_w_px = required_w_px.max(w);
            }
            for item in items_slice {
                match item {
                    MenuSpecItem::Divider => {}
                    MenuSpecItem::Header(title) => {
                        let w = 28.0 * scale + measure_px(title, shortcut_font_size);
                        required_w_px = required_w_px.max(w);
                    }
                    MenuSpecItem::Submenu { label, .. } => {
                        let w = 40.0 * scale
                            + check_w
                            + measure_px(label, label_font_size)
                            + 24.0 * scale;
                        required_w_px = required_w_px.max(w);
                    }
                    MenuSpecItem::Action {
                        label, shortcut, ..
                    } => {
                        let shortcut_text = format_linux_shortcut(shortcut);
                        let label_w = measure_px(label, label_font_size);
                        let shortcut_w = if shortcut_text.is_empty() {
                            0.0
                        } else {
                            20.0 * scale + measure_px(&shortcut_text, shortcut_font_size)
                        };
                        let row_w = 40.0 * scale + check_w + label_w + shortcut_w;
                        required_w_px = required_w_px.max(row_w);
                    }
                }
            }
        };

        measure_slice(&menu.items, None);
        for item in &menu.items {
            if let MenuSpecItem::Submenu { label, items, .. } = item {
                measure_slice(items, Some(label));
            }
        }

        let menu_w_px: f32 = if vw > 32.0 {
            required_w_px.min(vw - 16.0)
        } else {
            required_w_px
        };
        let est_h_px: f32 = (12.0
            + if submenu_title.is_some() { 34.0 } else { 0.0 }
            + page_items
                .iter()
                .map(|it| match it {
                    MenuSpecItem::Divider => 9.0,
                    MenuSpecItem::Header(_) => 24.0,
                    MenuSpecItem::Action { .. } | MenuSpecItem::Submenu { .. } => 32.0,
                })
                .sum::<f32>())
            * scale;

        let raw_x: f32 = menu.position.x / px(1.0);
        let raw_y: f32 = menu.position.y / px(1.0);
        let mut x = if menu.align_right {
            raw_x - menu_w_px
        } else {
            raw_x
        };
        let mut y = raw_y;
        if vw > 0.0 {
            x = x.clamp(8.0, (vw - menu_w_px - 8.0).max(8.0));
        }
        if vh > 0.0 {
            y = y.clamp(8.0, (vh - est_h_px - 8.0).max(8.0));
        }

        let mut rows: Vec<gpui::AnyElement> = Vec::with_capacity(page_items.len() + 2);
        if let Some(title) = submenu_title {
            rows.push(
                div()
                    .id("linux-popup-back")
                    .mx_1p5()
                    .mb_1()
                    .px_2p5()
                    .h(sp(30.0))
                    .rounded_lg()
                    .cursor_pointer()
                    .bg(theme.hover_bg)
                    .hover(|s| s.bg(theme.active_bg))
                    .relative()
                    .flex()
                    .items_center()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(ref mut state) = this.popup_menu {
                            state.submenu_path.pop();
                        }
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .path("icons/back.svg")
                            .size(sp(14.0))
                            .text_color(theme.text_secondary),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_sm()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.text)
                            .child(title),
                    )
                    .into_any_element(),
            );
        }

        for (idx, item) in page_items.iter().enumerate() {
            match item {
                MenuSpecItem::Divider => {
                    rows.push(
                        div()
                            .my_1()
                            .h(px(1.0))
                            .bg(theme.subtle_border)
                            .into_any_element(),
                    );
                }
                MenuSpecItem::Header(title) => {
                    rows.push(
                        div()
                            .px_3()
                            .pt_1()
                            .pb_0p5()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted)
                            .whitespace_nowrap()
                            .child(*title)
                            .into_any_element(),
                    );
                }
                MenuSpecItem::Submenu { label, .. } => {
                    let mut row = div()
                        .id(("linux-popup-sub", idx))
                        .mx_1p5()
                        .px_2p5()
                        .h(sp(30.0))
                        .rounded_lg()
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.hover_bg))
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_sm()
                        .text_color(theme.text)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(ref mut state) = this.popup_menu {
                                state.submenu_path.push(idx);
                            }
                            cx.notify();
                        }));

                    if has_any_check {
                        row = row.child(div().w(sp(14.0)).flex_shrink_0());
                    }

                    row = row
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .whitespace_nowrap()
                                .truncate()
                                .child(*label),
                        )
                        .child(
                            svg()
                                .path("icons/chevron-right.svg")
                                .size(sp(13.0))
                                .flex_shrink_0()
                                .text_color(theme.text_secondary),
                        );

                    rows.push(row.into_any_element());
                }
                MenuSpecItem::Action {
                    label,
                    shortcut,
                    checked,
                    radio,
                    enabled,
                    danger,
                    ..
                } => {
                    let shortcut_text = format_linux_shortcut(shortcut);
                    let text_col = if !*enabled {
                        theme.text_muted.opacity(0.55)
                    } else if *danger {
                        theme.danger
                    } else {
                        theme.text
                    };
                    let marker = match (*checked, *radio) {
                        (Some(true), true) => "●",
                        (Some(false), true) => "○",
                        (Some(true), false) => "✓",
                        (Some(false), false) => "",
                        (None, _) => "",
                    };

                    let mut row = div()
                        .id(("linux-popup-item", idx))
                        .mx_1p5()
                        .px_2p5()
                        .h(sp(30.0))
                        .rounded_lg()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_sm()
                        .text_color(text_col);

                    if *enabled {
                        let hover_bg = if *danger {
                            theme.danger.opacity(0.14)
                        } else {
                            theme.hover_bg
                        };
                        row = row
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover_bg))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(mut state) = this.popup_menu.take()
                                    && let Some(callback) = take_action_callback(
                                        &mut state.items,
                                        &state.submenu_path,
                                        idx,
                                    )
                                {
                                    callback(this, window, cx);
                                    cx.notify();
                                }
                            }));
                    }

                    if has_any_check {
                        row = row.child(
                            div()
                                .w(sp(14.0))
                                .flex_shrink_0()
                                .text_xs()
                                .text_color(if *checked == Some(true) {
                                    theme.accent
                                } else {
                                    theme.text_muted
                                })
                                .child(marker),
                        );
                    }

                    row = row.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .whitespace_nowrap()
                            .truncate()
                            .child(*label),
                    );

                    if !shortcut_text.is_empty() {
                        row = row.child(
                            div()
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(shortcut_text),
                        );
                    }

                    rows.push(row.into_any_element());
                }
            }
        }

        let max_h = if vh > 40.0 { vh - 16.0 } else { 600.0 };

        Some(
            div()
                .id("linux-popup-backdrop")
                .absolute()
                .inset_0()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.popup_menu = None;
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, _, _, cx| {
                        this.popup_menu = None;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .id("linux-popup-card")
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .w(px(menu_w_px))
                        .max_h(px(max_h))
                        .overflow_y_scroll()
                        .py_1p5()
                        .rounded_xl()
                        .bg(theme.elevated_bg)
                        .border_1()
                        .border_color(theme.border)
                        .shadow_xl()
                        .flex()
                        .flex_col()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                        .children(rows),
                )
                .into_any_element(),
        )
    }

    pub(super) fn open_context_menu(
        &mut self,
        position: Point<Pixels>,
        target_path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.build_context_menu_items(target_path.as_ref(), cx);
        show_menu(position, false, items, self, window, cx);
    }

    pub(super) fn open_sidebar_menu(
        &mut self,
        menu: SidebarMenuState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.build_sidebar_menu_items(&menu);
        show_menu(menu.position, false, items, self, window, cx);
    }

    pub(super) fn open_pathbar_menu(
        &mut self,
        place: PlaceKind,
        is_current: bool,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.build_pathbar_menu_items(&place, is_current, cx);
        show_menu(position, false, items, self, window, cx);
    }

    /// Pathbar context menu (`nautilus-pathbar-context-menu.ui`).
    fn build_pathbar_menu_items(
        &self,
        place: &PlaceKind,
        is_current: bool,
        cx: &Context<Self>,
    ) -> Vec<MenuSpecItem> {
        if !is_current {
            let p_win = place.clone();
            let p_tab = place.clone();
            let mut items = vec![
                MenuSpecItem::action(
                    "pb-open-win",
                    tr("Open in New Window"),
                    "",
                    "",
                    false,
                    false,
                    None,
                    true,
                    false,
                    move |_, _, cx| spawn_new_window(p_win.clone(), None, cx),
                ),
                MenuSpecItem::action(
                    "pb-open-tab",
                    tr("Open in New Tab"),
                    "",
                    "",
                    false,
                    false,
                    None,
                    true,
                    false,
                    move |this, _, cx| this.open_new_tab(p_tab.clone(), cx),
                ),
            ];
            if let PlaceKind::Directory(dir) = place {
                let dir_props = dir.clone();
                items.push(MenuSpecItem::action(
                    "pb-props",
                    tr("Properties"),
                    "",
                    "",
                    false,
                    false,
                    None,
                    true,
                    false,
                    move |this, _, cx| this.open_properties_for_path(&dir_props, cx),
                ));
            }
            return items;
        }

        // Current view menu (`current-view-menu` in `nautilus-pathbar-context-menu.ui`)
        let mut items = self.build_context_menu_items(None, cx);
        if let PlaceKind::Directory(dir) = place {
            let is_bookmarked = cx
                .global::<AppState>()
                .user_data
                .bookmarks
                .iter()
                .any(|b| &b.path == dir);
            let dir_bm = dir.clone();
            let bm_item = if is_bookmarked {
                MenuSpecItem::action(
                    "pb-unbookmark",
                    tr("Remove from Bookmarks"),
                    "",
                    "",
                    false,
                    false,
                    None,
                    true,
                    false,
                    move |_, _, cx| {
                        cx.global_mut::<AppState>()
                            .user_data
                            .remove_bookmark(&dir_bm);
                        notify_all_windows_user_data(cx);
                    },
                )
            } else {
                MenuSpecItem::action(
                    "pb-bookmark",
                    tr("Add to Bookmarks"),
                    "",
                    "",
                    false,
                    false,
                    None,
                    true,
                    false,
                    move |this, _, cx| {
                        cx.global_mut::<AppState>()
                            .user_data
                            .add_bookmark(dir_bm.clone());
                        notify_all_windows_user_data(cx);
                        this.show_toast(tr("Bookmark added"), false, cx);
                    },
                )
            };
            // Insert bookmark action right after Reload / Open in Terminal section
            let insert_at = items
                .iter()
                .position(|it| matches!(it, MenuSpecItem::Divider))
                .map(|i| i + 1)
                .unwrap_or(items.len());
            items.insert(insert_at, bm_item);
        }
        items
    }

    pub(super) fn open_sort_menu(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.build_sort_menu_items(cx);
        show_menu(position, true, items, self, window, cx);
    }

    pub(super) fn open_main_menu(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.build_main_menu_items(cx);
        show_menu(position, true, items, self, window, cx);
    }

    /// View options menu (`nautilus-view-controls.blp` + `nautilus-toolbar-view-menu.ui`).
    fn build_sort_menu_items(&self, cx: &Context<Self>) -> Vec<MenuSpecItem> {
        let settings = cx.global::<AppState>().settings.clone();
        let active_view = self.active().effective_view(&settings);
        let (can_zoom_out, can_zoom_in) = match active_view {
            ViewKind::Grid => (settings.grid_zoom_level > 0, settings.grid_zoom_level < 4),
            ViewKind::List => (settings.list_zoom_level > 0, settings.list_zoom_level < 2),
        };

        let mut items = vec![
            MenuSpecItem::action(
                "view-zoom-in",
                tr("Zoom In"),
                "⌘+",
                "+",
                true,
                false,
                None,
                can_zoom_in,
                false,
                |this, _, cx| {
                    let view = this
                        .active()
                        .effective_view(&cx.global::<AppState>().settings);
                    let s = &mut cx.global_mut::<AppState>().settings;
                    match view {
                        ViewKind::Grid => s.grid_zoom_level = (s.grid_zoom_level + 1).min(4),
                        ViewKind::List => s.list_zoom_level = (s.list_zoom_level + 1).min(2),
                    }
                    notify_all_windows_settings(cx);
                },
            ),
            MenuSpecItem::action(
                "view-zoom-out",
                tr("Zoom Out"),
                "⌘-",
                "-",
                true,
                false,
                None,
                can_zoom_out,
                false,
                |this, _, cx| {
                    let view = this
                        .active()
                        .effective_view(&cx.global::<AppState>().settings);
                    let s = &mut cx.global_mut::<AppState>().settings;
                    match view {
                        ViewKind::Grid => s.grid_zoom_level = s.grid_zoom_level.saturating_sub(1),
                        ViewKind::List => s.list_zoom_level = s.list_zoom_level.saturating_sub(1),
                    }
                    notify_all_windows_settings(cx);
                },
            ),
            MenuSpecItem::Divider,
        ];

        items.extend([
            MenuSpecItem::Header(tr("Sort")),
            MenuSpecItem::radio(
                "sort-az",
                tr("A-Z"),
                settings.sort_by == SortBy::Name && !settings.sort_descending,
                |_, _, cx| {
                    let s = &mut cx.global_mut::<AppState>().settings;
                    s.sort_by = SortBy::Name;
                    s.sort_descending = false;
                    notify_all_windows_settings(cx);
                },
            ),
            MenuSpecItem::radio(
                "sort-za",
                tr("Z-A"),
                settings.sort_by == SortBy::Name && settings.sort_descending,
                |_, _, cx| {
                    let s = &mut cx.global_mut::<AppState>().settings;
                    s.sort_by = SortBy::Name;
                    s.sort_descending = true;
                    notify_all_windows_settings(cx);
                },
            ),
            MenuSpecItem::radio(
                "sort-last-mod",
                tr("Last Modified"),
                settings.sort_by == SortBy::Modified && settings.sort_descending,
                |_, _, cx| {
                    let s = &mut cx.global_mut::<AppState>().settings;
                    s.sort_by = SortBy::Modified;
                    s.sort_descending = true;
                    notify_all_windows_settings(cx);
                },
            ),
            MenuSpecItem::radio(
                "sort-first-mod",
                tr("First Modified"),
                settings.sort_by == SortBy::Modified && !settings.sort_descending,
                |_, _, cx| {
                    let s = &mut cx.global_mut::<AppState>().settings;
                    s.sort_by = SortBy::Modified;
                    s.sort_descending = false;
                    notify_all_windows_settings(cx);
                },
            ),
            MenuSpecItem::radio(
                "sort-size",
                tr("Size"),
                settings.sort_by == SortBy::Size,
                |_, _, cx| {
                    let s = &mut cx.global_mut::<AppState>().settings;
                    if s.sort_by == SortBy::Size {
                        s.sort_descending = !s.sort_descending;
                    } else {
                        s.sort_by = SortBy::Size;
                        s.sort_descending = true;
                    }
                    notify_all_windows_settings(cx);
                },
            ),
            MenuSpecItem::radio(
                "sort-type",
                tr("Type"),
                settings.sort_by == SortBy::Type,
                |_, _, cx| {
                    let s = &mut cx.global_mut::<AppState>().settings;
                    if s.sort_by == SortBy::Type {
                        s.sort_descending = !s.sort_descending;
                    } else {
                        s.sort_by = SortBy::Type;
                        s.sort_descending = false;
                    }
                    notify_all_windows_settings(cx);
                },
            ),
            MenuSpecItem::Divider,
            MenuSpecItem::action(
                "view-hidden",
                tr("Show Hidden Files"),
                "⌘H",
                "h",
                true,
                false,
                Some(settings.show_hidden),
                true,
                false,
                |_, _, cx| {
                    let s = &mut cx.global_mut::<AppState>().settings;
                    s.show_hidden = !s.show_hidden;
                    notify_all_windows_settings(cx);
                },
            ),
            MenuSpecItem::Divider,
            MenuSpecItem::action(
                "sort-visible-cols",
                tr("Visible Columns…"),
                "",
                "",
                false,
                false,
                None,
                true,
                false,
                |this, _, cx| {
                    let current_dir = match &this.active().place {
                        PlaceKind::Directory(p) => Some(p.clone()),
                        _ => None,
                    };
                    let subtitle = this.active().place.title();
                    crate::visible_columns::open_native_visible_columns_window(
                        current_dir,
                        subtitle,
                        cx,
                    );
                },
            ),
        ]);

        items
    }

    /// Main app menu (`app_menu` in `nautilus-window.blp`).
    fn build_main_menu_items(&self, cx: &Context<Self>) -> Vec<MenuSpecItem> {
        let (can_undo, can_redo) = {
            let st = cx.global::<AppState>();
            (!st.undo_stack.is_empty(), !st.redo_stack.is_empty())
        };

        vec![
            MenuSpecItem::action(
                "mm-new-win",
                tr("New Window"),
                "⌘N",
                "n",
                true,
                false,
                None,
                true,
                false,
                |_, _, cx| {
                    spawn_new_window(PlaceKind::Directory(home_dir()), None, cx);
                },
            ),
            MenuSpecItem::action(
                "mm-new-tab",
                tr("New Tab"),
                "⌘T",
                "t",
                true,
                false,
                None,
                true,
                false,
                |this, _, cx| {
                    let place = this.active().place.clone();
                    this.open_new_tab(place, cx);
                },
            ),
            MenuSpecItem::Divider,
            MenuSpecItem::action(
                "mm-undo",
                tr("Undo"),
                "⌘Z",
                "z",
                true,
                false,
                None,
                can_undo,
                false,
                |this, _, cx| this.perform_undo(cx),
            ),
            MenuSpecItem::action(
                "mm-redo",
                tr("Redo"),
                "⇧⌘Z",
                "z",
                true,
                true,
                None,
                can_redo,
                false,
                |this, _, cx| this.perform_redo(cx),
            ),
            MenuSpecItem::Divider,
            MenuSpecItem::action(
                "mm-prefs",
                tr("Preferences"),
                "⌘,",
                ",",
                true,
                false,
                None,
                true,
                false,
                |_, _, cx| open_preferences_window(cx),
            ),
            MenuSpecItem::action(
                "mm-shortcuts",
                tr("Keyboard Shortcuts"),
                "⌘/",
                "/",
                true,
                false,
                None,
                true,
                false,
                |_, _, cx| open_shortcuts_window(cx),
            ),
            MenuSpecItem::action(
                "mm-help",
                tr("Help"),
                "F1",
                "\u{f704}",
                false,
                false,
                None,
                true,
                false,
                |_, _, cx| open_help_window(cx),
            ),
            MenuSpecItem::action(
                "mm-about",
                tr("About Files"),
                "",
                "",
                false,
                false,
                None,
                true,
                false,
                |_, _, cx| open_about_window(cx),
            ),
        ]
    }

    /// Background & selection context menus (`nautilus-files-view-context-menus.ui`).
    fn build_context_menu_items(
        &self,
        target_path: Option<&PathBuf>,
        cx: &Context<Self>,
    ) -> Vec<MenuSpecItem> {
        let selected = self.active().selected_entries();
        let in_dir = matches!(self.active().place, PlaceKind::Directory(_));
        let in_trash = matches!(self.active().place, PlaceKind::Trash);
        let trash_has_items = in_trash && !self.active().raw_entries.is_empty();
        let has_clipboard = cx.global::<AppState>().clipboard.is_some();

        let mut items = Vec::new();

        if target_path.is_some() && !selected.is_empty() {
            let first = selected[0].clone();
            let all_starred = selected.iter().all(|e| e.is_starred);
            let sel_paths: Vec<_> = selected.iter().map(|e| e.path.clone()).collect();
            let any_protected = sel_paths.iter().any(|p| is_protected_system_path(p));
            let sel_paths_star = sel_paths.clone();
            let sel_paths_del = sel_paths.clone();

            if in_trash {
                items.push(MenuSpecItem::action(
                    "ctx-restore",
                    tr("Restore From Trash"),
                    "",
                    "",
                    false,
                    false,
                    None,
                    true,
                    false,
                    |this, _, cx| this.restore_selected_from_trash(cx),
                ));
                items.push(MenuSpecItem::action(
                    "ctx-del-perm",
                    tr("Delete Permanently"),
                    "",
                    "",
                    false,
                    false,
                    None,
                    true,
                    true,
                    move |this, _, cx| this.request_permanent_delete(sel_paths_del.clone(), cx),
                ));
                items.push(MenuSpecItem::Divider);
                items.push(MenuSpecItem::action(
                    "ctx-props",
                    tr("Properties"),
                    "⌘I",
                    "i",
                    true,
                    false,
                    None,
                    true,
                    false,
                    |this, _, cx| this.open_properties_modal(cx),
                ));
            } else {
                if selected.len() == 1 && selected[0].is_dir {
                    let dir_path = selected[0].path.clone();
                    let dir_win = dir_path.clone();
                    let dir_term = dir_path.clone();
                    let open_entry = first.clone();
                    items.push(MenuSpecItem::submenu(
                        "ctx-open-sub",
                        tr("Open"),
                        vec![
                            MenuSpecItem::action(
                                "ctx-open",
                                tr("Open"),
                                "↵",
                                "\r",
                                false,
                                false,
                                None,
                                true,
                                false,
                                move |this, _, cx| this.activate_entry(&open_entry, cx),
                            ),
                            MenuSpecItem::action(
                                "ctx-open-tab",
                                tr("Open in New Tab"),
                                "⌘↵",
                                "\r",
                                true,
                                false,
                                None,
                                true,
                                false,
                                move |this, _, cx| {
                                    this.open_new_tab(PlaceKind::Directory(dir_path.clone()), cx);
                                },
                            ),
                            MenuSpecItem::action(
                                "ctx-open-win",
                                tr("Open in New Window"),
                                "⇧↵",
                                "\r",
                                false,
                                true,
                                None,
                                true,
                                false,
                                move |_, _, cx| {
                                    spawn_new_window(
                                        PlaceKind::Directory(dir_win.clone()),
                                        None,
                                        cx,
                                    );
                                },
                            ),
                        ],
                    ));
                    items.push(MenuSpecItem::action(
                        "ctx-open-term",
                        tr("Open in Terminal"),
                        "",
                        "",
                        false,
                        false,
                        None,
                        true,
                        false,
                        move |this, _, cx| {
                            if let Err(e) = open_in_terminal(&dir_term) {
                                this.show_toast(e.to_string(), true, cx);
                            }
                        },
                    ));
                } else {
                    items.push(MenuSpecItem::action(
                        "ctx-open",
                        tr("Open"),
                        "↵",
                        "\r",
                        false,
                        false,
                        None,
                        true,
                        false,
                        move |this, _, cx| this.activate_entry(&first, cx),
                    ));
                }

                items.push(MenuSpecItem::Divider);
                if !any_protected {
                    items.push(MenuSpecItem::action(
                        "ctx-cut",
                        tr("Cut"),
                        "⌘X",
                        "x",
                        true,
                        false,
                        None,
                        true,
                        false,
                        |this, _, cx| this.copy_selection(ClipboardMode::Cut, cx),
                    ));
                }
                items.push(MenuSpecItem::action(
                    "ctx-copy",
                    tr("Copy"),
                    "⌘C",
                    "c",
                    true,
                    false,
                    None,
                    true,
                    false,
                    |this, _, cx| this.copy_selection(ClipboardMode::Copy, cx),
                ));
                let all_archives = !selected.is_empty()
                    && selected.iter().all(|e| {
                        !e.is_dir
                            && e.path
                                .extension()
                                .and_then(|ext| ext.to_str())
                                .is_some_and(|ext| {
                                    matches!(
                                        ext.to_ascii_lowercase().as_str(),
                                        "zip"
                                            | "gz"
                                            | "tgz"
                                            | "bz2"
                                            | "tbz2"
                                            | "xz"
                                            | "txz"
                                            | "7z"
                                            | "rar"
                                            | "zst"
                                            | "lz4"
                                            | "tar"
                                    )
                                })
                    });
                items.push(MenuSpecItem::Divider);
                if selected.len() == 1 && !any_protected {
                    items.push(MenuSpecItem::action(
                        "ctx-rename",
                        tr("Rename…"),
                        "F2",
                        "\u{f705}",
                        false,
                        false,
                        None,
                        true,
                        false,
                        |this, window, cx| this.open_rename_dialog(window, cx),
                    ));
                }
                if selected.len() == 1 && selected[0].is_dir && in_dir && has_clipboard {
                    let paste_dir = selected[0].path.clone();
                    items.push(MenuSpecItem::action(
                        "ctx-paste-into",
                        tr("Paste Into Folder"),
                        "",
                        "",
                        false,
                        false,
                        None,
                        true,
                        false,
                        move |this, _, cx| this.paste_into_dir(paste_dir.clone(), cx),
                    ));
                }
                if in_dir && !all_archives {
                    items.push(MenuSpecItem::action(
                        "ctx-compress",
                        tr("Compress"),
                        "",
                        "",
                        false,
                        false,
                        None,
                        true,
                        false,
                        |this, _, cx| this.compress_selection(cx),
                    ));
                }
                items.push(MenuSpecItem::Divider);
                items.push(MenuSpecItem::action(
                    "ctx-star",
                    if all_starred {
                        tr("Unstar")
                    } else {
                        tr("Star")
                    },
                    "",
                    "",
                    false,
                    false,
                    None,
                    true,
                    false,
                    move |this, _, cx| this.toggle_star_for_paths(&sel_paths_star, cx),
                ));
                if selected.len() == 1 && selected[0].is_dir {
                    let dir_bm = selected[0].path.clone();
                    let is_bookmarked = cx
                        .global::<AppState>()
                        .user_data
                        .bookmarks
                        .iter()
                        .any(|b| b.path == dir_bm);
                    items.push(if is_bookmarked {
                        MenuSpecItem::action(
                            "ctx-unbookmark",
                            tr("Remove from Bookmarks"),
                            "",
                            "",
                            false,
                            false,
                            None,
                            true,
                            false,
                            move |_, _, cx| {
                                cx.global_mut::<AppState>()
                                    .user_data
                                    .remove_bookmark(&dir_bm);
                                notify_all_windows_user_data(cx);
                            },
                        )
                    } else {
                        MenuSpecItem::action(
                            "ctx-bookmark",
                            tr("Add to Bookmarks"),
                            "",
                            "",
                            false,
                            false,
                            None,
                            true,
                            false,
                            move |this, _, cx| {
                                cx.global_mut::<AppState>()
                                    .user_data
                                    .add_bookmark(dir_bm.clone());
                                notify_all_windows_user_data(cx);
                                this.show_toast(tr("Bookmark added"), false, cx);
                            },
                        )
                    });
                }
                if !any_protected {
                    items.push(MenuSpecItem::Divider);
                    items.push(MenuSpecItem::action(
                        "ctx-trash",
                        tr("Move to Trash"),
                        "⌘⌫",
                        "\u{8}",
                        true,
                        false,
                        None,
                        true,
                        false,
                        |this, _, cx| this.trash_selection(cx),
                    ));
                }
                items.push(MenuSpecItem::Divider);
                items.push(MenuSpecItem::action(
                    "ctx-props",
                    tr("Properties"),
                    "⌘I",
                    "i",
                    true,
                    false,
                    None,
                    true,
                    false,
                    |this, _, cx| this.open_properties_modal(cx),
                ));
            }
        } else {
            if in_dir {
                items.push(MenuSpecItem::action(
                    "ctx-bg-new-folder",
                    tr("New Folder…"),
                    "⌘⇧N",
                    "n",
                    true,
                    true,
                    None,
                    true,
                    false,
                    |this, window, cx| this.open_new_folder_dialog(window, cx),
                ));
                items.push(MenuSpecItem::action(
                    "ctx-bg-new-doc",
                    tr("New Document"),
                    "",
                    "",
                    false,
                    false,
                    None,
                    true,
                    false,
                    |this, _, cx| this.create_new_document_here(cx),
                ));
                items.push(MenuSpecItem::action(
                    "ctx-bg-term",
                    tr("Open in Terminal"),
                    "",
                    "",
                    false,
                    false,
                    None,
                    true,
                    false,
                    |this, _, cx| {
                        if let PlaceKind::Directory(ref dir) = this.active().place
                            && let Err(e) = open_in_terminal(dir)
                        {
                            this.show_toast(e.to_string(), true, cx);
                        }
                    },
                ));
                items.push(MenuSpecItem::Divider);
                items.push(MenuSpecItem::action(
                    "ctx-bg-paste",
                    tr("Paste"),
                    "⌘V",
                    "v",
                    true,
                    false,
                    None,
                    has_clipboard,
                    false,
                    |this, _, cx| this.paste_into_current(cx),
                ));
            }
            items.push(MenuSpecItem::action(
                "ctx-bg-sel-all",
                tr("Select All"),
                "⌘A",
                "a",
                true,
                false,
                None,
                true,
                false,
                |this, _, _cx| {
                    this.active_mut().select_all();
                },
            ));
            if in_trash {
                items.push(MenuSpecItem::Divider);
                items.push(MenuSpecItem::action(
                    "ctx-bg-empty-trash",
                    tr("Empty Trash…"),
                    "",
                    "",
                    false,
                    false,
                    None,
                    trash_has_items,
                    true,
                    |this, _, cx| {
                        this.modal = Some(ModalDialog::Confirm(ConfirmKind::EmptyTrash));
                        cx.notify();
                    },
                ));
            }
            if in_dir || in_trash {
                items.push(MenuSpecItem::Divider);
                items.push(MenuSpecItem::action(
                    "ctx-bg-props",
                    tr("Properties"),
                    "⌘I",
                    "i",
                    true,
                    false,
                    None,
                    true,
                    false,
                    |this, _, cx| this.open_properties_modal(cx),
                ));
            }
        }

        items
    }

    /// Sidebar row context menu (`nautilus-sidebar.c`).
    fn build_sidebar_menu_items(&self, menu: &SidebarMenuState) -> Vec<MenuSpecItem> {
        let place_open = menu.place.clone();
        let place_tab = menu.place.clone();
        let place_win = menu.place.clone();
        let can_open = &self.active().place != &menu.place;
        let is_trash = matches!(menu.place, PlaceKind::Trash);
        let is_recent = matches!(menu.place, PlaceKind::Recent);
        let dir_path = match &menu.place {
            PlaceKind::Directory(p) => Some(p.clone()),
            _ => None,
        };
        let is_ejectable = menu.is_volume
            && dir_path
                .as_ref()
                .is_some_and(|p| p != std::path::Path::new("/"));

        let mut items = vec![
            MenuSpecItem::action(
                "sb-ctx-open",
                tr("Open"),
                "",
                "",
                false,
                false,
                None,
                can_open,
                false,
                move |this, _, cx| this.navigate_to(place_open.clone(), cx),
            ),
            MenuSpecItem::action(
                "sb-ctx-new-tab",
                tr("Open in New Tab"),
                "",
                "",
                false,
                false,
                None,
                true,
                false,
                move |this, _, cx| this.open_new_tab(place_tab.clone(), cx),
            ),
            MenuSpecItem::action(
                "sb-ctx-new-win",
                tr("Open in New Window"),
                "",
                "",
                false,
                false,
                None,
                true,
                false,
                move |_, _, cx| spawn_new_window(place_win.clone(), None, cx),
            ),
        ];

        if menu.is_bookmark
            && let Some(bm_path) = dir_path.clone()
        {
            let bm_rename = bm_path.clone();
            let bm_name = menu
                .bookmark_name
                .clone()
                .unwrap_or_else(|| menu.place.title());
            items.push(MenuSpecItem::Divider);
            items.push(MenuSpecItem::action(
                "sb-ctx-bm-remove",
                tr("Remove from Bookmarks"),
                "",
                "",
                false,
                false,
                None,
                true,
                false,
                move |_, _, cx| {
                    cx.global_mut::<AppState>()
                        .user_data
                        .remove_bookmark(&bm_path);
                    notify_all_windows_user_data(cx);
                },
            ));
            items.push(MenuSpecItem::action(
                "sb-ctx-bm-rename",
                tr("Rename"),
                "",
                "",
                false,
                false,
                None,
                true,
                false,
                move |this, window, cx| {
                    this.open_rename_bookmark_dialog(
                        bm_rename.clone(),
                        bm_name.clone(),
                        window,
                        cx,
                    );
                },
            ));
        }

        if is_recent {
            items.push(MenuSpecItem::Divider);
            items.push(MenuSpecItem::action(
                "sb-ctx-recent-prefs",
                tr("Preferences"),
                "",
                "",
                false,
                false,
                None,
                true,
                false,
                |_, _, cx| open_preferences_window(cx),
            ));
        }

        if is_trash {
            items.push(MenuSpecItem::Divider);
            items.push(MenuSpecItem::action(
                "sb-ctx-trash-prefs",
                tr("Preferences"),
                "",
                "",
                false,
                false,
                None,
                true,
                false,
                |_, _, cx| open_preferences_window(cx),
            ));
            items.push(MenuSpecItem::Divider);
            items.push(MenuSpecItem::action(
                "sb-ctx-trash-empty",
                tr("Empty Trash…"),
                "",
                "",
                false,
                false,
                None,
                true,
                true,
                |this, _, cx| {
                    this.modal = Some(ModalDialog::Confirm(ConfirmKind::EmptyTrash));
                    cx.notify();
                },
            ));
        }

        if is_ejectable && let Some(vol_path) = dir_path.clone() {
            items.push(MenuSpecItem::Divider);
            items.push(MenuSpecItem::action(
                "sb-ctx-eject",
                tr("Eject"),
                "",
                "",
                false,
                false,
                None,
                true,
                false,
                move |this, _, cx| {
                    this.eject_volume(vol_path.clone(), cx);
                },
            ));
        }

        if let Some(p) = dir_path {
            items.push(MenuSpecItem::Divider);
            items.push(MenuSpecItem::action(
                "sb-ctx-term",
                tr("Open in Terminal"),
                "",
                "",
                false,
                false,
                None,
                true,
                false,
                move |this, _, cx| {
                    if let Err(e) = open_in_terminal(&p) {
                        this.show_toast(e.to_string(), true, cx);
                    }
                },
            ));
            let p_props = match &menu.place {
                PlaceKind::Directory(d) => d.clone(),
                _ => unreachable!(),
            };
            items.push(MenuSpecItem::action(
                "sb-ctx-props",
                tr("Properties"),
                "",
                "",
                false,
                false,
                None,
                true,
                false,
                move |this, _, cx| {
                    this.open_properties_for_path(&p_props, cx);
                },
            ));
        }

        items
    }

    pub(super) fn open_unmounted_volume_menu(
        &mut self,
        position: Point<Pixels>,
        device: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dev_open = device.clone();
        let dev_tab = device;
        let items = vec![
            MenuSpecItem::action(
                "sb-ctx-mount",
                tr("Mount"),
                "",
                "",
                false,
                false,
                None,
                true,
                false,
                move |this, _, cx| this.mount_volume_action(dev_open.clone(), false, cx),
            ),
            MenuSpecItem::action(
                "sb-ctx-mount-tab",
                tr("Open in New Tab"),
                "",
                "",
                false,
                false,
                None,
                true,
                false,
                move |this, _, cx| this.mount_volume_action(dev_tab.clone(), true, cx),
            ),
        ];
        show_menu(position, false, items, self, window, cx);
    }

    pub(super) fn mount_volume_action(
        &mut self,
        device: String,
        open_in_new_tab: bool,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |weak, cx| {
            let (result, volumes) = cx
                .background_executor()
                .spawn(async move {
                    let res = crate::fs_ops::mount_volume(&device);
                    let vols = crate::fs_model::list_volumes();
                    (res, vols)
                })
                .await;

            let _ = weak.update(cx, |this, cx| {
                this.volumes = volumes;
                match result {
                    Ok(mp) => {
                        let place = PlaceKind::Directory(mp);
                        if open_in_new_tab {
                            this.open_new_tab(place, cx);
                        } else {
                            this.navigate_to(place, cx);
                        }
                    }
                    Err(err) => {
                        this.show_toast(err.to_string(), true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn eject_volume(&mut self, vol_path: PathBuf, cx: &mut Context<Self>) {
        cx.spawn(async move |weak, cx| {
            let (res, volumes, vol_path) = cx
                .background_executor()
                .spawn(async move {
                    #[cfg(target_os = "macos")]
                    let res = std::process::Command::new("diskutil")
                        .arg("eject")
                        .arg(&vol_path)
                        .output();

                    #[cfg(target_os = "linux")]
                    let res = std::process::Command::new("gio")
                        .args(["mount", "-u"])
                        .arg(&vol_path)
                        .output()
                        .or_else(|_| {
                            std::process::Command::new("umount")
                                .arg(&vol_path)
                                .output()
                        });

                    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
                    let res: std::io::Result<std::process::Output> = Err(std::io::Error::new(
                        std::io::ErrorKind::Unsupported,
                        "Eject is not supported on this platform",
                    ));

                    let vols = if res.as_ref().is_ok_and(|out| out.status.success()) {
                        Some(crate::fs_model::list_volumes())
                    } else {
                        None
                    };
                    (res, vols, vol_path)
                })
                .await;

            let _ = weak.update(cx, |this, cx| match res {
                Ok(out) if out.status.success() => {
                    if let Some(vols) = volumes {
                        this.volumes = vols;
                    }
                    this.show_toast(tr("Device ejected"), false, cx);
                    if matches!(&this.active().place, PlaceKind::Directory(cur) if cur.starts_with(&vol_path)) {
                        this.navigate_to(PlaceKind::Directory(home_dir()), cx);
                    } else {
                        this.reload_active_tab_entries(cx);
                    }
                }
                Ok(out) => {
                    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    this.show_toast(
                        if err.is_empty() {
                            tr("Unable to eject").to_string()
                        } else {
                            err
                        },
                        true,
                        cx,
                    );
                }
                Err(e) => this.show_toast(e.to_string(), true, cx),
            });
        })
        .detach();
    }
}
