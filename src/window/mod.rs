mod dialogs;
mod grid_view;
mod headerbar;
mod list_view;
mod menus;
mod sidebar;
mod tab;

pub(crate) use headerbar::{
    apply_csd_border_and_radii, client_corner_radii, client_tiling, render_csd_drag_layer,
    render_resize_handles, render_window_control_buttons, sync_linux_client_corners,
};

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Entity, FocusHandle, Focusable, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollHandle, SharedString, Window,
    div, img, point, prelude::*, px, rems,
};

use crate::app_state::{
    AppState, CloseTab, CopySelected, CutSelected, DeletePermanentlySelected, DuplicateSelected,
    FocusLocation, GoBack, GoForward, GoHome, GoUp, NewFolder, NewTab, NewWindow, NextTab,
    OpenAbout, OpenHelp, OpenPreferences, OpenSelected, OpenShortcuts, PasteClipboard, PrevTab,
    RedoAction, Reload, RenameSelected, SelectAllItems, ShowProperties, ToggleFullscreen,
    ToggleHidden, ToggleMainMenu, ToggleSearch, ToggleSidebar, TrashSelected, UndoAction, ViewGrid,
    ViewList, ZoomIn, ZoomOut, ZoomReset, notify_all_windows_settings,
    notify_all_windows_user_data, open_about_window, open_help_window, open_preferences_window,
    open_shortcuts_window, sp, spawn_new_window, ui_scale,
};
use crate::config::{
    ClickPolicy, CustomFolderIcon, DEFAULT_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH, MIN_SIDEBAR_WIDTH,
    ViewKind, home_dir,
};
use crate::fs_model::{
    FileEntry, PlaceKind, VolumeInfo, has_macos_folder_tag, list_volumes, load_place_entries,
};
use crate::fs_ops::{
    ClipboardMode, ConflictAction, FileClipboard, TransferBatch, TransferKind, TransferStep,
    UndoOp, compress_items, create_empty_document, create_folder, delete_permanently,
    duplicate_items, empty_trash, is_protected_system_path, move_to_trash_tracked,
    open_with_default_app, rename_item, restore_from_trash,
};
use crate::i18n::tr;
use crate::search::search_entries_streaming;
use crate::system_icons::{
    SystemIconSource, generate_system_icon, resolve_linux_raster_icon, system_icon_task,
};
use crate::text_input::TextInput;
use crate::theme::AdwaitaTheme;
use crate::thumbnails::{
    VideoThumbKey, app_icon_key, custom_image_thumb_key, existing_cached_thumbnail,
    finder_folder_icon_key, generate_app_icon_thumbnail, generate_custom_image_thumbnail,
    generate_video_thumbnail, needs_raster_cache, video_thumb_key,
};

use dialogs::{ConfirmKind, ModalDialog};
use tab::TabState;

const SEARCH_DEBOUNCE_DELAY: Duration = Duration::from_millis(180);

#[derive(Debug, Clone)]
pub struct SidebarMenuState {
    pub position: Point<Pixels>,
    pub place: PlaceKind,
    pub is_bookmark: bool,
    pub is_volume: bool,
    pub bookmark_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ToastState {
    pub message: String,
    pub is_error: bool,
    pub generation: u64,
}

#[derive(Debug, Clone)]
pub struct DraggedFiles {
    pub paths: Vec<PathBuf>,
}

pub(super) fn dragged_paths_from_any(any: &dyn std::any::Any) -> Option<&[PathBuf]> {
    if let Some(dragged) = any.downcast_ref::<DraggedFiles>() {
        Some(&dragged.paths)
    } else if let Some(ext) = any.downcast_ref::<gpui::ExternalPaths>() {
        Some(ext.paths())
    } else {
        None
    }
}

pub(super) fn paths_can_drop_onto_dir(paths: &[PathBuf], dir: &std::path::Path) -> bool {
    !paths.is_empty() && paths.iter().all(|p| p != dir && !dir.starts_with(p))
}

pub(super) fn paths_can_drop_into_current_dir(paths: &[PathBuf], dir: &std::path::Path) -> bool {
    paths_can_drop_onto_dir(paths, dir) && paths.iter().all(|p| p.parent() != Some(dir))
}

pub(super) fn any_can_drop_to_trash(any: &dyn std::any::Any) -> bool {
    dragged_paths_from_any(any).is_some_and(|paths| {
        !paths.is_empty() && paths.iter().all(|p| !is_protected_system_path(p))
    })
}

pub(super) fn with_folder_drop<E: gpui::InteractiveElement>(
    el: E,
    dir: PathBuf,
    highlight: impl Fn(gpui::StyleRefinement) -> gpui::StyleRefinement + Clone + 'static,
    cx: &mut Context<FilesWindow>,
) -> E {
    let dir_check = dir.clone();
    let dir_internal = dir.clone();
    let dir_external = dir;
    let hl_internal = highlight.clone();
    let hl_external = highlight;
    el.can_drop(move |any, _, _| {
        dragged_paths_from_any(any).is_some_and(|paths| paths_can_drop_onto_dir(paths, &dir_check))
    })
    .drag_over::<DraggedFiles>(move |style, _, _, _| hl_internal(style))
    .drag_over::<gpui::ExternalPaths>(move |style, _, _, _| hl_external(style))
    .on_drop(cx.listener(move |this, dragged: &DraggedFiles, _, cx| {
        this.drop_paths_onto_folder(dragged.paths.clone(), dir_internal.clone(), cx);
    }))
    .on_drop(cx.listener(move |this, ext: &gpui::ExternalPaths, _, cx| {
        this.drop_paths_onto_folder(ext.paths().to_vec(), dir_external.clone(), cx);
    }))
}

pub(super) fn with_current_dir_drop<E: gpui::InteractiveElement>(
    el: E,
    dir: PathBuf,
    accent: gpui::Hsla,
    cx: &mut Context<FilesWindow>,
) -> E {
    let dir_check = dir.clone();
    let dir_hl_int = dir.clone();
    let dir_hl_ext = dir.clone();
    let dir_internal = dir.clone();
    let dir_external = dir;
    el.can_drop(move |any, _, _| {
        dragged_paths_from_any(any)
            .is_some_and(|paths| paths_can_drop_into_current_dir(paths, &dir_check))
    })
    .drag_over::<DraggedFiles>(move |style, dragged, _, _| {
        if paths_can_drop_into_current_dir(&dragged.paths, &dir_hl_int) {
            style
                .border_color(accent.opacity(0.65))
                .bg(accent.opacity(0.05))
        } else {
            style
        }
    })
    .drag_over::<gpui::ExternalPaths>(move |style, ext, _, _| {
        if paths_can_drop_into_current_dir(ext.paths(), &dir_hl_ext) {
            style
                .border_color(accent.opacity(0.65))
                .bg(accent.opacity(0.05))
        } else {
            style
        }
    })
    .on_drop(cx.listener(move |this, dragged: &DraggedFiles, _, cx| {
        this.drop_paths_onto_folder(dragged.paths.clone(), dir_internal.clone(), cx);
    }))
    .on_drop(cx.listener(move |this, ext: &gpui::ExternalPaths, _, cx| {
        this.drop_paths_onto_folder(ext.paths().to_vec(), dir_external.clone(), cx);
    }))
}

pub(super) fn external_drag_payload_for_files(
    dragged: &DraggedFiles,
) -> Option<gpui::ExternalDragPayload> {
    let entries: Vec<(PathBuf, bool)> = dragged
        .paths
        .iter()
        .filter(|p| p.exists() || std::fs::symlink_metadata(p).is_ok())
        .map(|p| (p.clone(), p.is_dir()))
        .collect();
    if entries.is_empty() {
        None
    } else {
        Some(gpui::ExternalDragPayload::Files(gpui::FileDragPaths::new(
            entries,
        )))
    }
}

pub struct DragFilesPreview {
    pub icon_source: gpui::ImageSource,
    pub contain: bool,
    pub label: SharedString,
    pub count: usize,
    pub cursor_offset: Point<Pixels>,
    pub bg: gpui::Hsla,
    pub border: gpui::Hsla,
    pub text: gpui::Hsla,
    pub accent: gpui::Hsla,
}

impl Render for DragFilesPreview {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut preview_img = img(self.icon_source.clone()).size(sp(22.0));
        if self.contain {
            preview_img = preview_img.object_fit(gpui::ObjectFit::Contain);
        }
        div()
            .pl(self.cursor_offset.x + px(12.0))
            .pt(self.cursor_offset.y + px(10.0))
            .child(
                div()
                    .px_3()
                    .py_1p5()
                    .rounded_lg()
                    .bg(self.bg)
                    .border_1()
                    .border_color(self.border)
                    .shadow_lg()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(preview_img)
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(self.text)
                            .max_w(sp(180.0))
                            .truncate()
                            .child(self.label.clone()),
                    )
                    .when(self.count > 1, |d| {
                        d.child(
                            div()
                                .px_1p5()
                                .py(px(1.0))
                                .rounded_full()
                                .bg(self.accent)
                                .text_color(gpui::white())
                                .text_size(rems(10.5 / 16.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .child(format!("{}", self.count)),
                        )
                    }),
            )
    }
}

#[derive(Debug, Clone)]
pub struct RubberBandState {
    pub start: Point<Pixels>,
    pub current: Point<Pixels>,
    pub base_selection: HashSet<PathBuf>,
    pub is_dragging: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct SidebarResizeState {
    pub start_x: Pixels,
    pub start_width: f32,
}

fn normalized_rect(a: Point<Pixels>, b: Point<Pixels>) -> Bounds<Pixels> {
    let min_x = a.x.min(b.x);
    let min_y = a.y.min(b.y);
    let max_x = a.x.max(b.x);
    let max_y = a.y.max(b.y);
    Bounds::new(
        point(min_x, min_y),
        gpui::size(max_x - min_x, max_y - min_y),
    )
}

fn rects_intersect(a: &Bounds<Pixels>, b: &Bounds<Pixels>) -> bool {
    a.left() <= b.right() && a.right() >= b.left() && a.top() <= b.bottom() && a.bottom() >= b.top()
}

pub struct FilesWindow {
    #[allow(dead_code)]
    pub id: u64,
    pub focus_handle: FocusHandle,
    pub tabs: Vec<TabState>,
    pub active_tab: usize,
    pub theme: AdwaitaTheme,
    pub sidebar_visible: bool,
    pub sidebar_narrow: bool,
    pub sidebar_narrow_override: bool,
    pub sidebar_width: f32,
    pub sidebar_resizing: Option<SidebarResizeState>,
    pub col_resizing: Option<ColumnResizeState>,
    pub volumes: Vec<VolumeInfo>,
    pub volumes_gen: u64,
    pub last_reload_at: Instant,
    pub location_editing: bool,
    pub location_input: Entity<TextInput>,
    pub search_input: Entity<TextInput>,
    pub dialog_input: Entity<TextInput>,
    pub modal: Option<ModalDialog>,
    pub toast: Option<ToastState>,
    pub toast_gen: u64,
    pub last_click: Option<(PathBuf, Instant)>,
    pub pathbar_drag_start: Option<Point<Pixels>>,
    pub pathbar_track_w: Rc<Cell<Pixels>>,
    pub pathbar_overflows: bool,
    pub pending_select_path: Option<PathBuf>,
    pub rubber_band: Option<RubberBandState>,
    pub suppress_rubber_band: bool,
    pub visible_item_bounds: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    pub view_bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    pub dir_watcher: Option<(PathBuf, crate::watcher::DirWatcher)>,
    pub grid_scroll_handle: ScrollHandle,
    pub list_scroll_handle: ScrollHandle,
    pub video_thumbs: HashMap<VideoThumbKey, Option<PathBuf>>,
    pub video_thumbs_pending: HashSet<VideoThumbKey>,
    pub quicklook_tx: async_channel::Sender<isize>,
    #[cfg(not(target_os = "macos"))]
    popup_menu: Option<menus::PopupMenuState>,
}

#[derive(Debug, Clone, Copy)]
pub struct ColumnResizeState {
    /// `None` resizes the fixed leading `Name` column; `Some(col)` resizes that column.
    pub column: Option<crate::config::ListColumn>,
    pub start_x: Pixels,
    pub start_width: f32,
}

impl FilesWindow {
    pub fn new(
        id: u64,
        initial_place: PlaceKind,
        select_path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);

        let (theme, sidebar_visible, sidebar_width, always_entry) = {
            let state = cx.global::<AppState>();
            (
                state.theme_for(window.appearance()),
                state.settings.sidebar_visible,
                state
                    .settings
                    .sidebar_width
                    .clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH),
                state.settings.always_use_location_entry,
            )
        };

        cx.observe_window_appearance(window, |this, window, cx| {
            this.theme = cx.global::<AppState>().theme_for(window.appearance());
            this.sync_input_colors(cx);
            cx.notify();
        })
        .detach();

        cx.observe_button_layout_changed(window, |_, _, cx| cx.notify())
            .detach();

        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active()
                && !this.active().search_open
                && this.modal.is_none()
                && this.last_reload_at.elapsed() >= Duration::from_secs(2)
            {
                this.reload_active_tab(cx);
            }
        })
        .detach();

        let weak = cx.weak_entity();
        let location_input = cx.new(|cx| {
            let mut input = TextInput::new(tr("Enter location path…"), cx);
            input.apply_colors(theme.text, theme.view_bg, theme.border, theme.accent);
            input
                .on_submit({
                    let weak = weak.clone();
                    move |text, _, window, cx| {
                        let raw = text.trim().to_string();
                        let weak = weak.clone();
                        window.defer(cx, move |window, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.submit_location(&raw, window, cx);
                            });
                        });
                    }
                })
                .on_escape({
                    let weak = weak.clone();
                    move |window, cx| {
                        let weak = weak.clone();
                        window.defer(cx, move |window, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                if !cx.global::<AppState>().settings.always_use_location_entry {
                                    this.location_editing = false;
                                }
                                this.focus_handle.focus(window, cx);
                                cx.notify();
                            });
                        });
                    }
                })
        });

        let search_input = cx.new(|cx| {
            let mut input = TextInput::new(tr("Search files…"), cx);
            input.apply_colors(theme.text, theme.view_bg, theme.border, theme.accent);
            input
                .on_change({
                    let weak = weak.clone();
                    move |text, window, cx| {
                        let q = text.to_string();
                        let weak = weak.clone();
                        window.defer(cx, move |_, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.on_search_query_changed(q, false, cx);
                            });
                        });
                    }
                })
                .on_escape({
                    let weak = weak.clone();
                    move |window, cx| {
                        let weak = weak.clone();
                        window.defer(cx, move |window, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.close_search(window, cx);
                            });
                        });
                    }
                })
        });

        let dialog_input = cx.new(|cx| {
            let mut input = TextInput::new("", cx);
            input.apply_colors(theme.text, theme.view_bg, theme.border, theme.accent);
            input
                .on_submit({
                    let weak = weak.clone();
                    move |_, _, window, cx| {
                        let weak = weak.clone();
                        window.defer(cx, move |window, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.confirm_active_dialog(window, cx);
                            });
                        });
                    }
                })
                .on_escape({
                    let weak = weak.clone();
                    move |window, cx| {
                        let weak = weak.clone();
                        window.defer(cx, move |window, cx| {
                            let _ = weak.update(cx, |this, cx| {
                                this.modal = None;
                                this.focus_handle.focus(window, cx);
                                cx.notify();
                            });
                        });
                    }
                })
        });

        let tab_id = cx.global_mut::<AppState>().alloc_tab_id();
        let initial_tab = TabState::new(tab_id, initial_place.clone());

        let quicklook_tx = {
            let (tx, rx) = async_channel::unbounded::<isize>();
            cx.spawn(async move |weak, cx| {
                while let Ok(delta) = rx.recv().await {
                    let ok = weak.update(cx, |this, cx| {
                        this.step_selection_for_quicklook(delta, cx);
                    });
                    if ok.is_err() {
                        break;
                    }
                }
            })
            .detach();
            tx
        };

        let mut win = Self {
            id,
            focus_handle,
            tabs: vec![initial_tab],
            active_tab: 0,
            theme,
            sidebar_visible,
            sidebar_narrow: Self::is_narrow_viewport(window),
            sidebar_narrow_override: false,
            sidebar_width,
            sidebar_resizing: None,
            col_resizing: None,
            volumes: Vec::new(),
            volumes_gen: 0,
            last_reload_at: Instant::now(),
            location_editing: always_entry,
            location_input,
            search_input,
            dialog_input,
            modal: None,
            toast: None,
            toast_gen: 0,
            last_click: None,
            pathbar_drag_start: None,
            pathbar_track_w: Rc::new(Cell::new(px(0.0))),
            pathbar_overflows: false,
            pending_select_path: select_path,
            rubber_band: None,
            suppress_rubber_band: false,
            visible_item_bounds: Rc::new(RefCell::new(Vec::new())),
            view_bounds: Rc::new(RefCell::new(None)),
            dir_watcher: None,
            grid_scroll_handle: ScrollHandle::new(),
            list_scroll_handle: ScrollHandle::new(),
            video_thumbs: HashMap::new(),
            video_thumbs_pending: HashSet::new(),
            quicklook_tx,
            #[cfg(not(target_os = "macos"))]
            popup_menu: None,
        };

        win.sync_location_input_text(cx);
        win.load_tab_entries(0, cx);
        win.refresh_volumes(cx);
        win
    }

    pub fn active(&self) -> &TabState {
        &self.tabs[self.active_tab]
    }

    pub fn active_mut(&mut self) -> &mut TabState {
        &mut self.tabs[self.active_tab]
    }

    fn sync_input_colors(&self, cx: &mut Context<Self>) {
        let theme = &self.theme;
        for input in [&self.location_input, &self.search_input, &self.dialog_input] {
            input.update(cx, |inp, cx| {
                inp.apply_colors(theme.text, theme.view_bg, theme.border, theme.accent);
                cx.notify();
            });
        }
    }

    pub fn on_settings_updated(&mut self, cx: &mut Context<Self>) {
        let (theme, always_entry, settings, starred) = {
            let st = cx.global::<AppState>();
            (
                st.theme_for(cx.window_appearance()),
                st.settings.always_use_location_entry,
                st.settings.clone(),
                st.user_data.starred.clone(),
            )
        };
        self.theme = theme;
        if self.sidebar_resizing.is_none() {
            self.sidebar_width = settings
                .sidebar_width
                .clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH);
        }
        if always_entry {
            self.location_editing = true;
        }
        self.sync_input_colors(cx);
        for tab in &mut self.tabs {
            tab.recompute_visible(&settings, &starred);
        }
        self.enqueue_video_thumbnails(cx);
        cx.notify();
    }

    pub fn on_user_data_updated(&mut self, cx: &mut Context<Self>) {
        let (settings, starred) = {
            let st = cx.global::<AppState>();
            (st.settings.clone(), st.user_data.starred.clone())
        };
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            tab.recompute_visible(&settings, &starred);
            if matches!(tab.place, PlaceKind::Starred | PlaceKind::Recent) && i == self.active_tab {
                // Reload dynamic views if active
            }
        }
        if matches!(self.active().place, PlaceKind::Starred | PlaceKind::Recent) {
            self.load_tab_entries(self.active_tab, cx);
        }
        self.enqueue_video_thumbnails(cx);
        cx.notify();
    }

    fn sync_location_input_text(&self, cx: &mut Context<Self>) {
        let text = match &self.active().place {
            PlaceKind::Directory(p) => p.to_string_lossy().into_owned(),
            PlaceKind::Recent => "recent://".to_string(),
            PlaceKind::Starred => "starred://".to_string(),
            PlaceKind::Trash => "trash://".to_string(),
        };
        self.location_input.update(cx, |inp, cx| {
            inp.set_text_cursor_end(text, cx);
        });
    }

    pub fn show_toast(
        &mut self,
        message: impl Into<String>,
        is_error: bool,
        cx: &mut Context<Self>,
    ) {
        self.toast_gen += 1;
        let generation = self.toast_gen;
        self.toast = Some(ToastState {
            message: message.into(),
            is_error,
            generation,
        });
        cx.notify();
        cx.spawn(async move |weak, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            let _ = weak.update(cx, |this, cx| {
                if this
                    .toast
                    .as_ref()
                    .is_some_and(|t| t.generation == generation)
                {
                    this.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn navigate_to(&mut self, place: PlaceKind, cx: &mut Context<Self>) {
        let idx = self.active_tab;
        if self.tabs[idx].place == place && !self.tabs[idx].search_open {
            return;
        }
        let prev = self.tabs[idx].place.clone();
        self.tabs[idx].cancel_search();
        self.tabs[idx].search_open = false;
        self.tabs[idx].search_query.clear();
        self.tabs[idx].back_stack.push(prev);
        self.tabs[idx].forward_stack.clear();
        self.tabs[idx].place = place;
        self.tabs[idx].clear_selection();
        if !cx.global::<AppState>().settings.always_use_location_entry {
            self.location_editing = false;
        }
        self.sync_location_input_text(cx);
        self.load_tab_entries(idx, cx);
        cx.notify();
    }

    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        let idx = self.active_tab;
        let Some(prev) = self.tabs[idx].back_stack.pop() else {
            return;
        };
        let cur = self.tabs[idx].place.clone();
        self.tabs[idx].cancel_search();
        self.tabs[idx].search_open = false;
        self.tabs[idx].forward_stack.push(cur);
        self.tabs[idx].place = prev;
        self.tabs[idx].clear_selection();
        self.sync_location_input_text(cx);
        self.load_tab_entries(idx, cx);
        cx.notify();
    }

    pub fn go_forward(&mut self, cx: &mut Context<Self>) {
        let idx = self.active_tab;
        let Some(next) = self.tabs[idx].forward_stack.pop() else {
            return;
        };
        let cur = self.tabs[idx].place.clone();
        self.tabs[idx].cancel_search();
        self.tabs[idx].search_open = false;
        self.tabs[idx].back_stack.push(cur);
        self.tabs[idx].place = next;
        self.tabs[idx].clear_selection();
        self.sync_location_input_text(cx);
        self.load_tab_entries(idx, cx);
        cx.notify();
    }

    pub fn go_up(&mut self, cx: &mut Context<Self>) {
        if let PlaceKind::Directory(ref dir) = self.active().place
            && let Some(parent) = dir.parent()
        {
            self.navigate_to(PlaceKind::Directory(parent.to_path_buf()), cx);
        }
    }

    pub(super) fn refresh_volumes(&mut self, cx: &mut Context<Self>) {
        self.volumes_gen += 1;
        let generation = self.volumes_gen;
        cx.spawn(async move |weak, cx| {
            let volumes = cx
                .background_executor()
                .spawn(async move { list_volumes() })
                .await;
            let _ = weak.update(cx, |this, cx| {
                if this.volumes_gen != generation {
                    return;
                }
                this.volumes = volumes;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn reload_active_tab_entries(&mut self, cx: &mut Context<Self>) {
        self.last_reload_at = Instant::now();
        let idx = self.active_tab;
        if self.tabs[idx].search_open && !self.tabs[idx].search_query.trim().is_empty() {
            let q = self.tabs[idx].search_query.clone();
            self.on_search_query_changed(q, true, cx);
        } else {
            self.load_tab_entries(idx, cx);
        }
    }

    pub fn reload_active_tab(&mut self, cx: &mut Context<Self>) {
        self.refresh_volumes(cx);
        self.reload_active_tab_entries(cx);
    }

    pub fn sync_dir_watcher(&mut self, cx: &mut Context<Self>) {
        let target_dir = match &self.active().place {
            PlaceKind::Directory(p) => Some(p.clone()),
            _ => None,
        };
        match target_dir {
            Some(dir) => {
                if self.dir_watcher.as_ref().is_some_and(|(p, _)| p == &dir) {
                    return;
                }
                self.dir_watcher = None;
                let (tx, rx) = async_channel::unbounded::<()>();
                if let Some(watcher) = crate::watcher::DirWatcher::watch(&dir, tx) {
                    self.dir_watcher = Some((dir, watcher));
                    cx.spawn(async move |weak, cx| {
                        while rx.recv().await.is_ok() {
                            let _ = weak.update(cx, |this, cx| {
                                if !this.active().search_open && this.modal.is_none() {
                                    this.reload_active_tab_entries(cx);
                                }
                            });
                        }
                    })
                    .detach();
                }
            }
            None => {
                self.dir_watcher = None;
            }
        }
    }

    pub fn load_tab_entries(&mut self, tab_idx: usize, cx: &mut Context<Self>) {
        if tab_idx >= self.tabs.len() {
            return;
        }
        self.last_reload_at = Instant::now();
        if tab_idx == self.active_tab {
            self.sync_dir_watcher(cx);
        }
        self.tabs[tab_idx].load_gen += 1;
        let generation = self.tabs[tab_idx].load_gen;
        let tab_id = self.tabs[tab_idx].id;
        let place = self.tabs[tab_idx].place.clone();
        self.tabs[tab_idx].loading = true;
        self.tabs[tab_idx].error = None;

        let (starred, recent) = {
            let st = cx.global::<AppState>();
            (st.user_data.starred.clone(), st.user_data.recent.clone())
        };

        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { load_place_entries(&place, &starred, &recent) })
                .await;

            let _ = weak.update(cx, |this, cx| {
                let Some(tab) = this.tabs.iter_mut().find(|t| t.id == tab_id) else {
                    return;
                };
                if tab.load_gen != generation {
                    return;
                }
                tab.loading = false;
                match result {
                    Ok(entries) => {
                        tab.raw_entries = entries;
                        tab.error = None;
                        let st = cx.global::<AppState>();
                        tab.recompute_visible(&st.settings, &st.user_data.starred);
                        if let Some(sel) = this.pending_select_path.take()
                            && let Some(pos) =
                                tab.visible_entries.iter().position(|e| e.path == sel)
                        {
                            tab.select_single(pos);
                        }
                    }
                    Err(err) => {
                        tab.raw_entries.clear();
                        tab.visible_entries.clear();
                        tab.error = Some(err);
                    }
                }
                this.enqueue_video_thumbnails(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn resolve_entry_icon(
        &self,
        entry: &FileEntry,
        use_system_icons: bool,
        custom_icons: &HashMap<PathBuf, CustomFolderIcon>,
        custom_colors: &HashMap<PathBuf, String>,
    ) -> (gpui::ImageSource, bool) {
        if let Some(custom_res) =
            self.resolve_custom_folder_icon(entry, use_system_icons, custom_icons, custom_colors)
        {
            return custom_res;
        }
        if use_system_icons {
            if let Some(raster_path) = resolve_linux_raster_icon(entry) {
                return (raster_path.into(), true);
            }
            if let Some((key, _)) = system_icon_task(entry)
                && let Some(cached) = self
                    .video_thumbs
                    .get(&key)
                    .and_then(|opt| opt.clone())
                    .or_else(|| existing_cached_thumbnail(&key))
            {
                return (cached.into(), true);
            }
            return (
                self.theme
                    .themed_icon_path(entry.plain_adwaita_icon_path())
                    .into(),
                false,
            );
        }
        (
            self.theme
                .themed_icon_path(entry.adwaita_icon_path())
                .into(),
            false,
        )
    }

    pub(super) fn resolve_custom_folder_icon(
        &self,
        entry: &FileEntry,
        use_system_icons: bool,
        custom_icons: &HashMap<PathBuf, CustomFolderIcon>,
        custom_colors: &HashMap<PathBuf, String>,
    ) -> Option<(gpui::ImageSource, bool)> {
        if !use_system_icons
            && let Some(app_icon_path) = app_icon_key(entry)
                .and_then(|k| self.video_thumbs.get(&k).and_then(|opt| opt.clone()))
        {
            return Some((app_icon_path.into(), true));
        }
        if !entry.is_dir {
            return None;
        }
        let custom_hex = custom_colors.get(&entry.path).map(String::as_str);
        if let Some(custom) = custom_icons.get(&entry.path) {
            match custom {
                CustomFolderIcon::Adwaita(asset) => {
                    if let Some(static_asset) = crate::assets::resolve_adwaita_folder_icon(asset) {
                        return Some((
                            self.theme
                                .themed_icon_path_with_color(static_asset, custom_hex)
                                .into(),
                            false,
                        ));
                    }
                }
                CustomFolderIcon::Image(img_path) => {
                    if needs_raster_cache(img_path) {
                        if let Some(cached) = custom_image_thumb_key(img_path)
                            .and_then(|k| self.video_thumbs.get(&k).and_then(|opt| opt.clone()))
                        {
                            return Some((cached.into(), true));
                        }
                    } else if img_path.is_file() {
                        return Some((img_path.clone().into(), true));
                    }
                }
            }
        }
        if custom_hex.is_some() {
            let base = if use_system_icons {
                entry.plain_adwaita_icon_path()
            } else {
                entry.adwaita_icon_path()
            };
            return Some((
                self.theme
                    .themed_icon_path_with_color(base, custom_hex)
                    .into(),
                false,
            ));
        }
        if !use_system_icons
            && let Some(finder_icon) = finder_folder_icon_key(entry)
                .and_then(|k| self.video_thumbs.get(&k).and_then(|opt| opt.clone()))
        {
            return Some((finder_icon.into(), true));
        }
        None
    }

    pub fn enqueue_video_thumbnails(&mut self, cx: &mut Context<Self>) {
        #[derive(Clone)]
        enum ThumbKind {
            Video,
            MacOsIcon,
            CustomImage,
            SystemIcon(SystemIconSource),
        }

        let (show_thumbs, use_system_icons, custom_icons, custom_colors) = {
            let st = cx.global::<AppState>();
            (
                st.settings.show_image_thumbnails,
                st.settings.use_system_icons,
                st.user_data.custom_folder_icons.clone(),
                st.user_data.custom_folder_colors.clone(),
            )
        };
        let mut keys: Vec<(VideoThumbKey, ThumbKind)> = Vec::new();
        for e in &self.active().visible_entries {
            let has_manual_custom = e.is_dir
                && (custom_icons.contains_key(&e.path) || custom_colors.contains_key(&e.path));
            if let Some(CustomFolderIcon::Image(img_path)) =
                e.is_dir.then(|| custom_icons.get(&e.path)).flatten()
                && needs_raster_cache(img_path)
                && let Some(k) = custom_image_thumb_key(img_path)
            {
                keys.push((k, ThumbKind::CustomImage));
            } else if use_system_icons && !has_manual_custom {
                if let Some((k, src)) = system_icon_task(e) {
                    keys.push((k, ThumbKind::SystemIcon(src)));
                }
            } else if !use_system_icons {
                if let Some(k) = app_icon_key(e) {
                    keys.push((k, ThumbKind::MacOsIcon));
                } else if e.is_dir && !has_manual_custom {
                    if let Some(k) = finder_folder_icon_key(e) {
                        keys.push((k, ThumbKind::MacOsIcon));
                    }
                }
            }

            if !e.is_dir
                && show_thumbs
                && let Some(k) = video_thumb_key(e)
            {
                keys.push((k, ThumbKind::Video));
            }
        }
        let mut to_generate = Vec::new();
        for (key, kind) in keys {
            if self.video_thumbs.contains_key(&key) || self.video_thumbs_pending.contains(&key) {
                continue;
            }
            if let Some(cached) = existing_cached_thumbnail(&key) {
                self.video_thumbs.insert(key, Some(cached));
            } else {
                self.video_thumbs_pending.insert(key.clone());
                to_generate.push((key, kind));
            }
        }
        if to_generate.is_empty() {
            return;
        }

        let (tx, rx) = async_channel::unbounded();
        cx.background_executor()
            .spawn(async move {
                for (key, kind) in to_generate {
                    let thumb = match kind {
                        ThumbKind::MacOsIcon => generate_app_icon_thumbnail(&key),
                        ThumbKind::CustomImage => generate_custom_image_thumbnail(&key),
                        ThumbKind::Video => generate_video_thumbnail(&key),
                        ThumbKind::SystemIcon(src) => generate_system_icon(&key, &src),
                    };
                    if tx.send((key, thumb)).await.is_err() {
                        break;
                    }
                }
            })
            .detach();

        cx.spawn(async move |weak, cx| {
            while let Ok((key, thumb)) = rx.recv().await {
                let updated = weak.update(cx, |this, cx| {
                    this.video_thumbs_pending.remove(&key);
                    this.video_thumbs.insert(key, thumb);
                    cx.notify();
                });
                if updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn submit_location(&mut self, raw: &str, window: &mut Window, cx: &mut Context<Self>) {
        let trimmed = raw.trim();
        let target = if trimmed == "trash://" {
            Some(PlaceKind::Trash)
        } else if trimmed == "recent://" {
            Some(PlaceKind::Recent)
        } else if trimmed == "starred://" {
            Some(PlaceKind::Starred)
        } else {
            let expanded = if let Some(rest) = trimmed.strip_prefix("~/") {
                home_dir().join(rest)
            } else if trimmed == "~" {
                home_dir()
            } else {
                PathBuf::from(trimmed)
            };
            if expanded.is_dir() {
                Some(PlaceKind::Directory(expanded))
            } else if expanded.is_file() {
                let _ = open_with_default_app(&expanded);
                None
            } else {
                #[cfg(target_os = "macos")]
                show_native_alert_sheet(window, tr("Location not found"), trimmed);
                #[cfg(not(target_os = "macos"))]
                self.show_toast(
                    format!("{}: {}", tr("Location not found"), trimmed),
                    true,
                    cx,
                );
                None
            }
        };

        if let Some(place) = target {
            self.navigate_to(place, cx);
            self.focus_handle.focus(window, cx);
        }
    }

    fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let open = !self.active().search_open;
        if open {
            self.active_mut().search_open = true;
            self.search_input.update(cx, |inp, cx| {
                inp.set_text("", cx);
                inp.focus_handle.focus(window, cx);
            });
        } else {
            self.close_search(window, cx);
        }
        cx.notify();
    }

    fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let idx = self.active_tab;
        self.tabs[idx].cancel_search();
        self.tabs[idx].search_open = false;
        self.tabs[idx].search_query.clear();
        self.focus_handle.focus(window, cx);
        self.load_tab_entries(idx, cx);
        cx.notify();
    }

    fn on_search_query_changed(&mut self, query: String, immediate: bool, cx: &mut Context<Self>) {
        let idx = self.active_tab;
        self.tabs[idx].cancel_search();
        self.tabs[idx].search_query = query.clone();

        if query.trim().is_empty() {
            self.load_tab_entries(idx, cx);
            return;
        }

        if !self.tabs[idx].place_supports_disk_search() {
            let st = cx.global::<AppState>();
            self.tabs[idx].recompute_visible(&st.settings, &st.user_data.starred);
            self.enqueue_video_thumbnails(cx);
            cx.notify();
            return;
        }

        let PlaceKind::Directory(root) = self.tabs[idx].place.clone() else {
            return;
        };

        let cancel = Arc::new(AtomicBool::new(false));
        self.tabs[idx].search_cancel = Some(cancel.clone());
        self.tabs[idx].load_gen += 1;
        let generation = self.tabs[idx].load_gen;
        let tab_id = self.tabs[idx].id;
        self.tabs[idx].loading = true;
        cx.notify();

        let (recursive, show_hidden, starred) = {
            let st = cx.global::<AppState>();
            (
                st.settings.recursive_search,
                st.settings.show_hidden,
                st.user_data.starred.clone(),
            )
        };

        cx.spawn(async move |weak, cx| {
            if !immediate {
                cx.background_executor().timer(SEARCH_DEBOUNCE_DELAY).await;
                let still_current = weak
                    .update(cx, |this, _| {
                        this.tabs
                            .iter()
                            .find(|t| t.id == tab_id)
                            .is_some_and(|t| t.should_run_debounced_search(generation, &cancel))
                    })
                    .unwrap_or(false);
                if !still_current {
                    return;
                }
            }

            let (tx, rx) = async_channel::unbounded();
            let search_cancel = cancel.clone();
            cx.background_executor()
                .spawn(async move {
                    search_entries_streaming(
                        &root,
                        &query,
                        recursive,
                        show_hidden,
                        &starred,
                        &search_cancel,
                        |batch| {
                            if tx.send_blocking(batch).is_err() {
                                search_cancel.store(true, AtomicOrdering::Relaxed);
                            }
                        },
                    );
                })
                .detach();

            let mut received_any = false;
            while let Ok(batch) = rx.recv().await {
                let first_batch = !received_any;
                received_any = true;
                let keep_going = weak
                    .update(cx, |this, cx| {
                        let Some(tab) = this.tabs.iter_mut().find(|t| t.id == tab_id) else {
                            return false;
                        };
                        if tab.load_gen != generation || cancel.load(AtomicOrdering::Relaxed) {
                            return false;
                        }
                        if first_batch {
                            tab.raw_entries = batch;
                        } else {
                            tab.raw_entries.extend(batch);
                        }
                        let st = cx.global::<AppState>();
                        tab.recompute_visible(&st.settings, &st.user_data.starred);
                        this.enqueue_video_thumbnails(cx);
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    cancel.store(true, AtomicOrdering::Relaxed);
                    break;
                }
            }

            let _ = weak.update(cx, |this, cx| {
                let Some(tab) = this.tabs.iter_mut().find(|t| t.id == tab_id) else {
                    return;
                };
                if tab.load_gen != generation || cancel.load(AtomicOrdering::Relaxed) {
                    return;
                }
                tab.loading = false;
                if !received_any {
                    tab.raw_entries.clear();
                    let st = cx.global::<AppState>();
                    tab.recompute_visible(&st.settings, &st.user_data.starred);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_new_tab(&mut self, place: PlaceKind, cx: &mut Context<Self>) {
        let id = cx.global_mut::<AppState>().alloc_tab_id();
        self.tabs.push(TabState::new(id, place));
        self.active_tab = self.tabs.len() - 1;
        self.sync_location_input_text(cx);
        self.load_tab_entries(self.active_tab, cx);
        cx.notify();
    }

    pub fn switch_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.tabs.len() {
            self.active_tab = idx;
            self.sync_location_input_text(cx);
            self.sync_dir_watcher(cx);
            self.enqueue_video_thumbnails(cx);
            cx.notify();
        }
    }

    pub fn close_tab(&mut self, idx: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.len() <= 1 {
            window.remove_window();
            return;
        }
        self.tabs[idx].cancel_search();
        self.tabs.remove(idx);
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        }
        self.sync_location_input_text(cx);
        self.sync_dir_watcher(cx);
        cx.notify();
    }

    pub fn activate_entry(&mut self, entry: &FileEntry, cx: &mut Context<Self>) {
        if entry.is_dir {
            self.navigate_to(PlaceKind::Directory(entry.path.clone()), cx);
        } else {
            cx.global_mut::<AppState>()
                .user_data
                .record_recent(entry.path.clone());
            if let Err(err) = open_with_default_app(&entry.path) {
                self.show_toast(err.to_string(), true, cx);
            }
        }
    }

    pub fn handle_entry_mouse_down(
        &mut self,
        idx: usize,
        event: &gpui::MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.suppress_rubber_band = true;
        self.focus_handle.focus(window, cx);
        let Some(entry) = self.active().visible_entries.get(idx).cloned() else {
            return;
        };

        let secondary = crate::app_state::is_secondary_modifier(&event.modifiers);

        if event.modifiers.shift {
            self.active_mut().select_range(idx);
        } else if secondary {
            self.active_mut().toggle_select(idx);
        } else if !self.active().selected_paths.contains(&entry.path) {
            self.active_mut().select_single(idx);
        } else {
            self.active_mut().focused_index = Some(idx);
        }
        self.sync_quicklook_if_visible(cx);
        cx.notify();
    }

    pub fn handle_entry_clicked(
        &mut self,
        idx: usize,
        event: &gpui::ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus_handle.focus(window, cx);
        let Some(entry) = self.active().visible_entries.get(idx).cloned() else {
            return;
        };

        let secondary = crate::app_state::is_secondary_modifier(&event.modifiers());
        if event.modifiers().shift || secondary {
            return;
        }

        let click_policy = cx.global::<AppState>().settings.click_policy;
        let now = Instant::now();
        let is_double = event.click_count() >= 2
            || self.last_click.as_ref().is_some_and(|(p, t)| {
                p == &entry.path && now.duration_since(*t) < Duration::from_millis(420)
            });

        if self.active().selected_paths.len() > 1
            || !self.active().selected_paths.contains(&entry.path)
        {
            self.active_mut().select_single(idx);
        }

        if click_policy == ClickPolicy::Single || is_double {
            self.last_click = None;
            self.activate_entry(&entry, cx);
        } else {
            self.last_click = Some((entry.path, now));
        }
        cx.notify();
    }

    pub fn drop_paths_onto_folder(
        &mut self,
        paths: Vec<PathBuf>,
        dest_dir: PathBuf,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        if paths.iter().any(|p| is_protected_system_path(p)) {
            self.show_toast(
                tr("Protected system folder cannot be modified or deleted"),
                true,
                cx,
            );
            return;
        }
        let batch = TransferBatch {
            kind: TransferKind::Move,
            remaining_sources: paths,
            dest_dir,
            apply_all: None,
            affected: Vec::new(),
            moved_pairs: Vec::new(),
            clear_clipboard_on_finish: false,
            tab_id: self.active().id,
        };
        self.run_transfer_batch(batch, None, cx);
    }

    pub fn run_transfer_batch(
        &mut self,
        mut batch: TransferBatch,
        first_resolution: Option<ConflictAction>,
        cx: &mut Context<Self>,
    ) {
        let scheme = cx.global::<AppState>().settings.color_scheme;
        crate::progress::begin_transfer_progress(scheme, cx);
        let (tx, rx) = async_channel::unbounded::<crate::fs_ops::TransferProgress>();

        cx.spawn(async move |_, cx| {
            while let Ok(p) = rx.recv().await {
                let _ = cx.update(|cx| {
                    let s = cx.global::<AppState>().settings.color_scheme;
                    crate::progress::update_transfer_progress(&p, s, cx);
                });
            }
        })
        .detach();

        cx.spawn(async move |weak, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    let step = batch.advance_with_progress(first_resolution, |p| {
                        let _ = tx.try_send(p.clone());
                    })?;
                    Ok::<_, anyhow::Error>((batch, step))
                })
                .await;

            let _ = weak.update(cx, |this, cx| {
                crate::progress::finish_transfer_progress(cx);
                match outcome {
                    Ok((batch, TransferStep::Completed)) => {
                        if batch.clear_clipboard_on_finish {
                            cx.global_mut::<AppState>().clipboard = None;
                        }
                        if !batch.affected.is_empty() {
                            let undo_op = match batch.kind {
                                TransferKind::Copy => UndoOp::Copy {
                                    created: batch.affected.clone(),
                                    trashed: Vec::new(),
                                },
                                TransferKind::Move => UndoOp::Move {
                                    pairs: batch.moved_pairs.clone(),
                                },
                            };
                            cx.global_mut::<AppState>().push_undo(undo_op);
                        }
                        if let Some(first) = batch.affected.first() {
                            this.pending_select_path = Some(first.clone());
                        }
                        if !batch.affected.is_empty() && batch.kind == TransferKind::Move {
                            let dest_name = batch
                                .dest_dir
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("folder")
                                .to_string();
                            this.show_toast(
                                format!(
                                    "{} ({}) → {}",
                                    tr("Moved"),
                                    batch.affected.len(),
                                    dest_name
                                ),
                                false,
                                cx,
                            );
                        }
                        if let Some(idx) = this.tabs.iter().position(|t| t.id == batch.tab_id) {
                            this.load_tab_entries(idx, cx);
                        }
                    }
                    Ok((batch, TransferStep::Conflict { src, dest })) => {
                        let name = dest
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("item")
                            .to_string();
                        let is_dir = src.is_dir() || dest.is_dir();
                        let kind = batch.kind;
                        let scheme = cx.global::<AppState>().settings.color_scheme;
                        let win_entity = cx.entity();
                        crate::conflict_dialog::open_native_conflict_dialog(
                            &name,
                            &dest,
                            is_dir,
                            kind,
                            scheme,
                            cx,
                            move |resolution, cx| {
                                win_entity.update(cx, |this, cx| match resolution {
                                    None => {
                                        if !batch.affected.is_empty()
                                            && let Some(idx) =
                                                this.tabs.iter().position(|t| t.id == batch.tab_id)
                                        {
                                            this.load_tab_entries(idx, cx);
                                        }
                                        cx.notify();
                                    }
                                    Some((act, apply_all)) => {
                                        let mut batch = batch;
                                        if apply_all && !matches!(act, ConflictAction::Rename(_)) {
                                            batch.apply_all = Some(act.clone());
                                        }
                                        this.run_transfer_batch(batch, Some(act), cx);
                                    }
                                });
                            },
                        );
                    }
                    Err(e) => {
                        this.show_toast(e.to_string(), true, cx);
                    }
                }
            });
        })
        .detach();
    }

    pub fn resolve_conflict(
        &mut self,
        action: Option<ConflictAction>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(ModalDialog::Conflict(mut state)) = self.modal.take() else {
            return;
        };
        match action {
            None => {
                if !state.batch.affected.is_empty()
                    && let Some(idx) = self.tabs.iter().position(|t| t.id == state.batch.tab_id)
                {
                    self.load_tab_entries(idx, cx);
                }
                self.focus_handle.focus(window, cx);
                cx.notify();
            }
            Some(act) => {
                if state.apply_to_all && !matches!(act, ConflictAction::Rename(_)) {
                    state.batch.apply_all = Some(act.clone());
                }
                self.focus_handle.focus(window, cx);
                self.run_transfer_batch(state.batch, Some(act), cx);
            }
        }
    }

    pub fn drop_paths_to_trash(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() || matches!(self.active().place, PlaceKind::Trash) {
            return;
        }
        if paths.iter().any(|p| is_protected_system_path(p)) {
            self.show_toast(
                tr("Protected system folder cannot be modified or deleted"),
                true,
                cx,
            );
            return;
        }
        match move_to_trash_tracked(&paths) {
            Ok(trashed) if !trashed.is_empty() => {
                let n = trashed.len();
                cx.global_mut::<AppState>()
                    .push_undo(UndoOp::Trash { items: trashed });
                self.show_toast(format!("{} ({})", tr("Moved to Trash"), n), false, cx);
                self.load_tab_entries(self.active_tab, cx);
            }
            Ok(_) => {}
            Err(e) => self.show_toast(e.to_string(), true, cx),
        }
    }

    pub fn begin_rubber_band(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.suppress_rubber_band {
            self.suppress_rubber_band = false;
            return;
        }
        self.focus_handle.focus(window, cx);

        let secondary = crate::app_state::is_secondary_modifier(&event.modifiers);
        let additive = event.modifiers.shift || secondary;
        let base_selection = if additive {
            self.active().selected_paths.clone()
        } else {
            self.active_mut().clear_selection();
            HashSet::new()
        };

        self.rubber_band = Some(RubberBandState {
            start: event.position,
            current: event.position,
            base_selection,
            is_dragging: false,
        });
        cx.notify();
    }

    pub fn update_rubber_band(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(ref mut rb) = self.rubber_band else {
            return;
        };
        rb.current = pos;

        let dx = (rb.current.x - rb.start.x).abs();
        let dy = (rb.current.y - rb.start.y).abs();
        if !rb.is_dragging && dx < px(5.0) && dy < px(5.0) {
            return;
        }
        rb.is_dragging = true;
        self.last_click = None;

        let sel_rect = normalized_rect(rb.start, rb.current);
        let mut new_sel = rb.base_selection.clone();
        let mut first_idx: Option<usize> = None;
        let mut last_idx: Option<usize> = None;

        {
            let bounds = self.visible_item_bounds.borrow();
            let entries = &self.tabs[self.active_tab].visible_entries;
            for (idx, rect) in bounds.iter().enumerate() {
                if idx >= entries.len() {
                    break;
                }
                if rects_intersect(&sel_rect, rect) {
                    new_sel.insert(entries[idx].path.clone());
                    if first_idx.is_none() {
                        first_idx = Some(idx);
                    }
                    last_idx = Some(idx);
                }
            }
        }

        let tab = self.active_mut();
        tab.selected_paths = new_sel;
        if tab.anchor_index.is_none() {
            tab.anchor_index = first_idx;
        }
        if last_idx.is_some() {
            tab.focused_index = last_idx;
        }
        cx.notify();
    }

    pub fn finish_rubber_band(&mut self, cx: &mut Context<Self>) {
        if self.rubber_band.take().is_some() {
            self.sync_quicklook_if_visible(cx);
            cx.notify();
        }
    }

    pub fn clamp_sidebar_width(width: f32, window: &Window) -> f32 {
        let scale = ui_scale(window);
        let viewport_w: f32 = (window.viewport_size().width / px(1.0)) / scale;
        let max_for_window = if viewport_w > 0.0 {
            MAX_SIDEBAR_WIDTH.min((viewport_w - 300.0).max(MIN_SIDEBAR_WIDTH))
        } else {
            MAX_SIDEBAR_WIDTH
        };
        width.clamp(MIN_SIDEBAR_WIDTH, max_for_window)
    }

    pub fn effective_sidebar_width(&self, window: &Window) -> f32 {
        Self::clamp_sidebar_width(self.sidebar_width, window)
    }

    const SIDEBAR_AUTO_HIDE_WIDTH: f32 = 740.0;

    fn is_narrow_viewport_width(viewport_w: f32, scale: f32) -> bool {
        viewport_w > 0.0 && viewport_w < Self::SIDEBAR_AUTO_HIDE_WIDTH * scale
    }

    pub fn is_narrow_viewport(window: &Window) -> bool {
        let viewport_w = f32::from(window.viewport_size().width);
        Self::is_narrow_viewport_width(viewport_w, ui_scale(window))
    }

    fn effective_sidebar_visible_for(
        pref_visible: bool,
        narrow: bool,
        narrow_override: bool,
    ) -> bool {
        if narrow {
            narrow_override
        } else {
            pref_visible
        }
    }

    pub fn sync_sidebar_responsive_state(&mut self, window: &Window) {
        let narrow = Self::is_narrow_viewport(window);
        if narrow != self.sidebar_narrow {
            self.sidebar_narrow = narrow;
            self.sidebar_narrow_override = false;
        }
    }

    pub fn effective_sidebar_visible(&self, window: &Window) -> bool {
        Self::effective_sidebar_visible_for(
            self.sidebar_visible,
            Self::is_narrow_viewport(window),
            self.sidebar_narrow_override,
        )
    }

    pub fn toggle_sidebar(&mut self, window: &Window, cx: &mut Context<Self>) {
        if Self::is_narrow_viewport(window) {
            self.sidebar_narrow_override = !self.sidebar_narrow_override;
        } else {
            self.sidebar_visible = !self.sidebar_visible;
            cx.global_mut::<AppState>().settings.sidebar_visible = self.sidebar_visible;
            notify_all_windows_settings(cx);
        }
        cx.notify();
    }

    pub fn update_sidebar_resize(
        &mut self,
        pos_x: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.sidebar_resizing else {
            return;
        };
        let delta: f32 = ((pos_x - drag.start_x) / px(1.0)) / ui_scale(window);
        let next = Self::clamp_sidebar_width(drag.start_width + delta, window);
        if (next - self.sidebar_width).abs() > 0.25 {
            self.sidebar_width = next;
            cx.notify();
        }
    }

    pub fn finish_sidebar_resize(&mut self, cx: &mut Context<Self>) {
        if self.sidebar_resizing.take().is_some() {
            let width = self
                .sidebar_width
                .clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH);
            cx.global_mut::<AppState>().settings.sidebar_width = width;
            notify_all_windows_settings(cx);
            cx.notify();
        }
    }

    pub fn update_column_resize(&mut self, pos_x: Pixels, window: &Window, cx: &mut Context<Self>) {
        let Some(drag) = self.col_resizing else {
            return;
        };
        let delta: f32 = ((pos_x - drag.start_x) / px(1.0)) / ui_scale(window);
        let s = &mut cx.global_mut::<AppState>().settings;
        match drag.column {
            None => {
                let next = (drag.start_width + delta).clamp(140.0, 700.0);
                s.name_column_width = Some(next);
                cx.notify();
            }
            Some(col) => {
                let next = (drag.start_width + delta).clamp(56.0, 500.0);
                let dir = match &self.active().place {
                    PlaceKind::Directory(p) => Some(p.clone()),
                    _ => None,
                };
                let cols = if let Some(d) = dir
                    && let Some(custom) = s.folder_list_columns.get_mut(&d)
                {
                    custom
                } else {
                    &mut s.list_columns
                };
                if let Some(cfg) = cols.iter_mut().find(|c| c.column == col) {
                    cfg.width = Some(next);
                    cx.notify();
                }
            }
        }
    }

    pub fn finish_column_resize(&mut self, cx: &mut Context<Self>) {
        if self.col_resizing.take().is_some() {
            notify_all_windows_settings(cx);
            cx.notify();
        }
    }

    pub fn reset_column_width(
        &mut self,
        column: Option<crate::config::ListColumn>,
        cx: &mut Context<Self>,
    ) {
        self.col_resizing = None;
        let dir = match &self.active().place {
            PlaceKind::Directory(p) => Some(p.clone()),
            _ => None,
        };
        let s = &mut cx.global_mut::<AppState>().settings;
        match column {
            None => {
                s.name_column_width = None;
                notify_all_windows_settings(cx);
                cx.notify();
            }
            Some(col) => {
                let cols = if let Some(d) = dir
                    && let Some(custom) = s.folder_list_columns.get_mut(&d)
                {
                    custom
                } else {
                    &mut s.list_columns
                };
                if let Some(cfg) = cols.iter_mut().find(|c| c.column == col) {
                    cfg.width = None;
                    notify_all_windows_settings(cx);
                    cx.notify();
                }
            }
        }
    }

    pub fn reset_sidebar_width(&mut self, cx: &mut Context<Self>) {
        self.sidebar_resizing = None;
        self.sidebar_width = DEFAULT_SIDEBAR_WIDTH;
        cx.global_mut::<AppState>().settings.sidebar_width = DEFAULT_SIDEBAR_WIDTH;
        notify_all_windows_settings(cx);
        cx.notify();
    }

    fn grid_columns(&self, cx: &App) -> usize {
        if self
            .active()
            .effective_view(&cx.global::<AppState>().settings)
            == ViewKind::List
        {
            return 1;
        }
        let bounds = self.visible_item_bounds.borrow();
        let Some(first) = bounds.first() else {
            return 1;
        };
        let first_y = first.origin.y;
        bounds
            .iter()
            .take_while(|b| (b.origin.y - first_y).abs() < px(8.0))
            .count()
            .max(1)
    }

    fn ensure_item_visible(&self, idx: usize, cx: &App) {
        let view_kind = self
            .active()
            .effective_view(&cx.global::<AppState>().settings);
        let handle = match view_kind {
            ViewKind::Grid => &self.grid_scroll_handle,
            ViewKind::List => &self.list_scroll_handle,
        };
        let bounds_ref = self.visible_item_bounds.borrow();
        let view_ref = *self.view_bounds.borrow();
        let (Some(item), Some(vp)) = (bounds_ref.get(idx), view_ref) else {
            return;
        };
        let mut offset = handle.offset();
        let pad = px(12.0);
        if item.top() < vp.top() + pad {
            offset.y += (vp.top() + pad) - item.top();
            handle.set_offset(offset);
        } else if item.bottom() > vp.bottom() - pad {
            offset.y -= item.bottom() - (vp.bottom() - pad);
            handle.set_offset(offset);
        }
    }

    fn render_rubber_band(&self) -> Option<gpui::AnyElement> {
        let rb = self.rubber_band.as_ref()?;
        if !rb.is_dragging {
            return None;
        }
        let vb = (*self.view_bounds.borrow())?;
        let raw = normalized_rect(rb.start, rb.current);
        let left = raw.left().max(vb.left());
        let top = raw.top().max(vb.top());
        let right = raw.right().min(vb.right());
        let bottom = raw.bottom().min(vb.bottom());
        if right <= left || bottom <= top {
            return None;
        }
        Some(
            div()
                .absolute()
                .left(left - vb.left())
                .top(top - vb.top())
                .w(right - left)
                .h(bottom - top)
                .bg(self.theme.accent.opacity(0.16))
                .border_1()
                .border_color(self.theme.accent.opacity(0.75))
                .rounded(px(2.0))
                .into_any_element(),
        )
    }

    // --- File operations ---

    pub fn open_new_folder_dialog(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let PlaceKind::Directory(parent) = self.active().place.clone() else {
            return;
        };
        let scheme = cx.global::<AppState>().settings.color_scheme;
        let tab_id = self.active().id;
        let weak = cx.weak_entity();
        crate::input_dialog::open_native_input_dialog(
            tr("New Folder"),
            tr("Folder name"),
            tr("Create"),
            tr("Untitled Folder"),
            false,
            false,
            scheme,
            cx,
            move |input_text, cx| {
                let _ = weak.update(cx, |this, cx| match create_folder(&parent, &input_text) {
                    Ok(created) => {
                        cx.global_mut::<AppState>().push_undo(UndoOp::CreateFolder {
                            path: created.clone(),
                        });
                        this.pending_select_path = Some(created);
                        if let Some(idx) = this.tabs.iter().position(|t| t.id == tab_id) {
                            this.load_tab_entries(idx, cx);
                        }
                    }
                    Err(e) => {
                        this.show_toast(e.to_string(), true, cx);
                    }
                });
            },
        );
    }

    pub fn open_rename_dialog(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.active().selected_entries();
        let Some(entry) = selected.first().cloned() else {
            return;
        };
        if matches!(self.active().place, PlaceKind::Trash) {
            return;
        }
        if is_protected_system_path(&entry.path) {
            self.show_toast(
                tr("Protected system folder cannot be modified or deleted"),
                true,
                cx,
            );
            return;
        }
        let scheme = cx.global::<AppState>().settings.color_scheme;
        let tab_id = self.active().id;
        let weak = cx.weak_entity();
        let target = entry.path.clone();
        crate::input_dialog::open_native_input_dialog(
            tr("Rename"),
            tr("Name"),
            tr("Rename"),
            &entry.name,
            !entry.is_dir,
            true,
            scheme,
            cx,
            move |input_text, cx| {
                let _ = weak.update(cx, |this, cx| match rename_item(&target, &input_text) {
                    Ok(new_path) => {
                        if new_path != target {
                            cx.global_mut::<AppState>().push_undo(UndoOp::Rename {
                                from: target,
                                to: new_path.clone(),
                            });
                        }
                        this.pending_select_path = Some(new_path);
                        if let Some(idx) = this.tabs.iter().position(|t| t.id == tab_id) {
                            this.load_tab_entries(idx, cx);
                        }
                    }
                    Err(e) => {
                        this.show_toast(e.to_string(), true, cx);
                    }
                });
            },
        );
    }

    pub fn confirm_active_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(modal) = self.modal.take() else {
            return;
        };
        match modal {
            ModalDialog::Confirm(ConfirmKind::DeletePermanently { paths }) => {
                match delete_permanently(&paths) {
                    Ok(n) => {
                        self.show_toast(
                            format!("{} ({})", tr("Deleted permanently"), n),
                            false,
                            cx,
                        );
                        self.load_tab_entries(self.active_tab, cx);
                    }
                    Err(e) => self.show_toast(e.to_string(), true, cx),
                }
            }
            ModalDialog::Confirm(ConfirmKind::EmptyTrash) => match empty_trash() {
                Ok(()) => {
                    self.show_toast(tr("Trash emptied"), false, cx);
                    self.load_tab_entries(self.active_tab, cx);
                }
                Err(e) => self.show_toast(e.to_string(), true, cx),
            },
            ModalDialog::Conflict(_) => {}
        }
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    pub fn open_rename_bookmark_dialog(
        &mut self,
        path: PathBuf,
        current_name: String,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let scheme = cx.global::<AppState>().settings.color_scheme;
        crate::input_dialog::open_native_input_dialog(
            tr("Rename"),
            tr("Name"),
            tr("Rename"),
            &current_name,
            false,
            true,
            scheme,
            cx,
            move |input_text, cx| {
                cx.global_mut::<AppState>()
                    .user_data
                    .rename_bookmark(&path, &input_text);
                notify_all_windows_user_data(cx);
            },
        );
    }

    pub fn open_properties_for_path(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        let Some(entry) = FileEntry::from_path(path, &cx.global::<AppState>().user_data.starred)
        else {
            return;
        };
        self.open_properties_entry(entry, cx);
    }

    pub fn open_properties_modal(&mut self, cx: &mut Context<Self>) {
        let selected = self.active().selected_entries();
        let entry = match selected.first() {
            Some(e) => e.clone(),
            None => {
                if let PlaceKind::Directory(ref dir) = self.active().place
                    && let Some(dir_entry) =
                        FileEntry::from_path(dir, &cx.global::<AppState>().user_data.starred)
                {
                    dir_entry
                } else {
                    return;
                }
            }
        };
        self.open_properties_entry(entry, cx);
    }

    fn open_properties_entry(&mut self, entry: FileEntry, cx: &mut Context<Self>) {
        crate::app_state::open_properties_window(entry, cx.entity().downgrade(), cx);
    }

    pub fn copy_selection(&mut self, mode: ClipboardMode, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = self
            .active()
            .selected_entries()
            .into_iter()
            .map(|e| e.path)
            .collect();
        if paths.is_empty() {
            return;
        }
        if mode == ClipboardMode::Cut && paths.iter().any(|p| is_protected_system_path(p)) {
            self.show_toast(
                tr("Protected system folder cannot be modified or deleted"),
                true,
                cx,
            );
            return;
        }
        let count = paths.len();
        let text_paths = paths
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("\n");
        cx.write_to_clipboard(ClipboardItem::new_string(text_paths));
        cx.global_mut::<AppState>().clipboard = Some(FileClipboard { mode, paths });
        let msg = match mode {
            ClipboardMode::Copy => format!("{} ({})", tr("Copied"), count),
            ClipboardMode::Cut => format!("{} ({})", tr("Cut"), count),
        };
        self.show_toast(msg, false, cx);
    }

    pub fn paste_into_current(&mut self, cx: &mut Context<Self>) {
        let PlaceKind::Directory(dest_dir) = self.active().place.clone() else {
            return;
        };
        self.paste_into_dir(dest_dir, cx);
    }

    pub fn paste_into_dir(&mut self, dest_dir: PathBuf, cx: &mut Context<Self>) {
        let Some(clip) = cx.global::<AppState>().clipboard.clone() else {
            return;
        };
        let batch = TransferBatch {
            kind: match clip.mode {
                ClipboardMode::Copy => TransferKind::Copy,
                ClipboardMode::Cut => TransferKind::Move,
            },
            remaining_sources: clip.paths,
            dest_dir,
            apply_all: None,
            affected: Vec::new(),
            moved_pairs: Vec::new(),
            clear_clipboard_on_finish: clip.mode == ClipboardMode::Cut,
            tab_id: self.active().id,
        };
        self.run_transfer_batch(batch, None, cx);
    }

    pub fn compress_selection(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.active().place, PlaceKind::Directory(_)) {
            return;
        }
        let paths: Vec<PathBuf> = self
            .active()
            .selected_entries()
            .into_iter()
            .map(|e| e.path)
            .collect();
        if paths.is_empty() {
            return;
        }
        let tab_id = self.active().id;
        self.show_toast(tr("Compressing Files"), false, cx);
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { compress_items(&paths) })
                .await;
            let _ = weak.update(cx, |this, cx| match res {
                Ok(zip_path) => {
                    let name = zip_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("Archive.zip")
                        .to_string();
                    this.pending_select_path = Some(zip_path);
                    this.show_toast(tr("Compressed “%s”").replacen("%s", &name, 1), false, cx);
                    if let Some(idx) = this.tabs.iter().position(|t| t.id == tab_id) {
                        this.load_tab_entries(idx, cx);
                    }
                }
                Err(e) => this.show_toast(e.to_string(), true, cx),
            });
        })
        .detach();
    }

    pub fn duplicate_selection(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.active().place, PlaceKind::Directory(_)) {
            return;
        }
        let paths: Vec<PathBuf> = self
            .active()
            .selected_entries()
            .into_iter()
            .map(|e| e.path)
            .collect();
        if paths.is_empty() {
            return;
        }
        let tab_id = self.active().id;
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { duplicate_items(&paths) })
                .await;
            let _ = weak.update(cx, |this, cx| match res {
                Ok(created) => {
                    if !created.is_empty() {
                        cx.global_mut::<AppState>().push_undo(UndoOp::Copy {
                            created: created.clone(),
                            trashed: Vec::new(),
                        });
                    }
                    if let Some(first) = created.first() {
                        this.pending_select_path = Some(first.clone());
                    }
                    if let Some(idx) = this.tabs.iter().position(|t| t.id == tab_id) {
                        this.load_tab_entries(idx, cx);
                    }
                }
                Err(e) => this.show_toast(e.to_string(), true, cx),
            });
        })
        .detach();
    }

    pub fn trash_selection(&mut self, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = self
            .active()
            .selected_entries()
            .into_iter()
            .map(|e| e.path)
            .collect();
        if paths.is_empty() {
            return;
        }
        if paths.iter().any(|p| is_protected_system_path(p)) {
            self.show_toast(
                tr("Protected system folder cannot be modified or deleted"),
                true,
                cx,
            );
            return;
        }
        if matches!(self.active().place, PlaceKind::Trash) {
            self.request_permanent_delete(paths, cx);
            return;
        }
        let tab_id = self.active().id;
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { move_to_trash_tracked(&paths) })
                .await;
            let _ = weak.update(cx, |this, cx| match res {
                Ok(trashed) => {
                    let n = trashed.len();
                    if n > 0 {
                        cx.global_mut::<AppState>()
                            .push_undo(UndoOp::Trash { items: trashed });
                    }
                    this.show_toast(format!("{} ({})", tr("Moved to Trash"), n), false, cx);
                    if let Some(idx) = this.tabs.iter().position(|t| t.id == tab_id) {
                        this.load_tab_entries(idx, cx);
                    }
                }
                Err(e) => this.show_toast(e.to_string(), true, cx),
            });
        })
        .detach();
    }

    pub fn request_permanent_delete(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        if paths.iter().any(|p| is_protected_system_path(p)) {
            self.show_toast(
                tr("Protected system folder cannot be modified or deleted"),
                true,
                cx,
            );
            return;
        }
        if cx.global::<AppState>().settings.confirm_delete_permanently {
            self.modal = Some(ModalDialog::Confirm(ConfirmKind::DeletePermanently {
                paths,
            }));
            cx.notify();
        } else {
            match delete_permanently(&paths) {
                Ok(n) => {
                    self.show_toast(format!("{} ({})", tr("Deleted permanently"), n), false, cx);
                    self.load_tab_entries(self.active_tab, cx);
                }
                Err(e) => self.show_toast(e.to_string(), true, cx),
            }
        }
    }

    pub fn toggle_star_for_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let mut macos_tagged_only = false;
        let mut changed = false;
        {
            let ud = &mut cx.global_mut::<AppState>().user_data;
            for p in paths {
                if !ud.starred.contains(p) && p.is_dir() && has_macos_folder_tag(p) {
                    macos_tagged_only = true;
                    continue;
                }
                ud.toggle_star(p);
                changed = true;
            }
        }
        if changed {
            notify_all_windows_user_data(cx);
        }
        if macos_tagged_only {
            self.show_toast(
                tr("Tagged folders on macOS are starred automatically. Remove the tag in Finder to unstar."),
                false,
                cx,
            );
        }
    }

    pub fn create_new_document_here(&mut self, cx: &mut Context<Self>) {
        let PlaceKind::Directory(ref dir) = self.active().place else {
            return;
        };
        match create_empty_document(dir, &format!("{}.txt", tr("Untitled Document"))) {
            Ok(path) => {
                cx.global_mut::<AppState>()
                    .push_undo(UndoOp::CreateFile { path: path.clone() });
                self.pending_select_path = Some(path);
                self.load_tab_entries(self.active_tab, cx);
            }
            Err(e) => self.show_toast(e.to_string(), true, cx),
        }
    }

    pub fn perform_undo(&mut self, cx: &mut Context<Self>) {
        let Some(mut op) = cx.global_mut::<AppState>().undo_stack.pop() else {
            return;
        };
        match op.undo() {
            Ok(()) => {
                cx.global_mut::<AppState>().redo_stack.push(op);
                self.reload_active_tab(cx);
            }
            Err(e) => {
                cx.global_mut::<AppState>().undo_stack.push(op);
                self.show_toast(e.to_string(), true, cx);
            }
        }
    }

    pub fn perform_redo(&mut self, cx: &mut Context<Self>) {
        let Some(mut op) = cx.global_mut::<AppState>().redo_stack.pop() else {
            return;
        };
        match op.redo() {
            Ok(()) => {
                cx.global_mut::<AppState>().undo_stack.push(op);
                self.reload_active_tab(cx);
            }
            Err(e) => {
                cx.global_mut::<AppState>().redo_stack.push(op);
                self.show_toast(e.to_string(), true, cx);
            }
        }
    }

    pub fn restore_selected_from_trash(&mut self, cx: &mut Context<Self>) {
        let paths: Vec<PathBuf> = self
            .active()
            .selected_entries()
            .into_iter()
            .map(|e| e.path)
            .collect();
        if paths.is_empty() {
            return;
        }
        match restore_from_trash(&paths) {
            Ok(n) => {
                self.show_toast(format!("{} ({})", tr("Restored"), n), false, cx);
                self.load_tab_entries(self.active_tab, cx);
            }
            Err(e) => self.show_toast(e.to_string(), true, cx),
        }
    }

    fn sync_quicklook_if_visible(&self, cx: &mut App) {
        if crate::quicklook::is_visible() {
            let paths: Vec<PathBuf> = self
                .active()
                .selected_entries()
                .into_iter()
                .map(|e| e.path)
                .collect();
            crate::quicklook::update_if_visible(&paths, Some(&self.quicklook_tx), cx);
        }
    }

    fn step_selection_for_quicklook(&mut self, delta: isize, cx: &mut Context<Self>) {
        let len = self.active().visible_entries.len();
        if len == 0 {
            return;
        }
        let cur = self.active().focused_index.unwrap_or(0);
        let next = ((cur as isize + delta).rem_euclid(len as isize)) as usize;
        self.active_mut().select_single(next);
        self.ensure_item_visible(next, cx);
        self.sync_quicklook_if_visible(cx);
        cx.notify();
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        #[cfg(not(target_os = "macos"))]
        if let Some(ref mut menu) = self.popup_menu {
            if event.keystroke.key == "escape" {
                if !menu.submenu_path.is_empty() {
                    menu.submenu_path.pop();
                } else {
                    self.popup_menu = None;
                    self.focus_handle.focus(window, cx);
                }
                cx.notify();
            }
            return;
        }
        if self.modal.is_some() {
            if event.keystroke.key == "escape" {
                self.modal = None;
                self.focus_handle.focus(window, cx);
                cx.notify();
            }
            return;
        }
        if event.keystroke.key == "escape" {
            if self.active().search_open {
                self.close_search(window, cx);
                return;
            }
            if !self.active().selected_paths.is_empty() {
                self.active_mut().clear_selection();
                self.sync_quicklook_if_visible(cx);
                cx.notify();
                return;
            }
        }
        if event.keystroke.key == "space"
            && self.focus_handle.is_focused(window)
            && !event.keystroke.modifiers.platform
            && !event.keystroke.modifiers.control
            && !event.keystroke.modifiers.alt
        {
            let paths: Vec<PathBuf> = self
                .active()
                .selected_entries()
                .into_iter()
                .map(|e| e.path)
                .collect();
            if !paths.is_empty() || crate::quicklook::is_visible() {
                crate::quicklook::toggle(window, &paths, &self.quicklook_tx, cx);
                cx.notify();
                return;
            }
        }
        if event.keystroke.key == "enter" && !self.active().selected_paths.is_empty() {
            if let Some(first) = self.active().selected_entries().first().cloned() {
                let mods = &event.keystroke.modifiers;
                if first.is_dir
                    && crate::app_state::is_secondary_modifier(mods)
                    && !mods.shift
                    && !mods.alt
                {
                    self.open_new_tab(PlaceKind::Directory(first.path), cx);
                } else if first.is_dir && mods.shift && !mods.control && !mods.platform && !mods.alt
                {
                    spawn_new_window(PlaceKind::Directory(first.path), None, cx);
                } else if !mods.control && !mods.platform && !mods.shift && !mods.alt {
                    self.activate_entry(&first, cx);
                }
            }
        }
        let len = self.active().visible_entries.len();
        if len > 0
            && !event.keystroke.modifiers.platform
            && !event.keystroke.modifiers.control
            && !event.keystroke.modifiers.alt
        {
            let cols = self.grid_columns(cx);
            let cur = self.active().focused_index;
            let next_idx = match event.keystroke.key.as_str() {
                "right" => Some(cur.map(|i| (i + 1).min(len - 1)).unwrap_or(0)),
                "left" => Some(cur.map(|i| i.saturating_sub(1)).unwrap_or(0)),
                "down" => Some(cur.map(|i| (i + cols).min(len - 1)).unwrap_or(0)),
                "up" => Some(cur.map(|i| i.saturating_sub(cols)).unwrap_or(0)),
                "home" => Some(0),
                "end" => Some(len - 1),
                _ => None,
            };

            if let Some(target) = next_idx {
                if event.keystroke.modifiers.shift {
                    if self.active().anchor_index.is_none() {
                        self.active_mut().anchor_index = cur.or(Some(target));
                    }
                    self.active_mut().select_range(target);
                } else {
                    self.active_mut().select_single(target);
                }
                self.ensure_item_visible(target, cx);
                self.sync_quicklook_if_visible(cx);
                cx.notify();
            }
        }
    }
}

impl Focusable for FilesWindow {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for FilesWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_sidebar_responsive_state(window);
        let sidebar_visible = self.effective_sidebar_visible(window);
        let expected_theme = cx.global::<AppState>().theme_for(window.appearance());
        if expected_theme.is_dark != self.theme.is_dark
            || expected_theme.accent != self.theme.accent
        {
            self.theme = expected_theme;
            self.sync_input_colors(cx);
        }
        let theme = self.theme.clone();
        let active_view = self
            .active()
            .effective_view(&cx.global::<AppState>().settings);

        let mut root = div()
            .id("files-window-root")
            .track_focus(&self.focus_handle)
            .key_context("FilesWindow")
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_action(cx.listener(|this, _: &NewTab, _, cx| {
                let place = this.active().place.clone();
                this.open_new_tab(place, cx);
            }))
            .on_action(cx.listener(|_, _: &NewWindow, _, cx| {
                spawn_new_window(PlaceKind::Directory(home_dir()), None, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| {
                this.close_tab(this.active_tab, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PrevTab, _, cx| {
                if this.tabs.len() > 1 {
                    let idx = if this.active_tab == 0 {
                        this.tabs.len() - 1
                    } else {
                        this.active_tab - 1
                    };
                    this.switch_tab(idx, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NextTab, _, cx| {
                if this.tabs.len() > 1 {
                    let idx = (this.active_tab + 1) % this.tabs.len();
                    this.switch_tab(idx, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &GoBack, _, cx| this.go_back(cx)))
            .on_action(cx.listener(|this, _: &GoForward, _, cx| this.go_forward(cx)))
            .on_action(cx.listener(|this, _: &GoUp, _, cx| this.go_up(cx)))
            .on_action(cx.listener(|this, _: &GoHome, _, cx| {
                this.navigate_to(PlaceKind::Directory(home_dir()), cx);
            }))
            .on_action(cx.listener(|this, _: &Reload, _, cx| this.reload_active_tab(cx)))
            .on_action(cx.listener(|this, _: &FocusLocation, window, cx| {
                this.location_editing = true;
                this.sync_location_input_text(cx);
                this.location_input.update(cx, |inp, cx| {
                    inp.select_all(cx);
                    inp.focus_handle.focus(window, cx);
                });
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ToggleSearch, window, cx| {
                this.toggle_search(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, window, cx| {
                this.toggle_sidebar(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ToggleMainMenu, window, cx| {
                let scale = ui_scale(window);
                let pos = point(
                    window.viewport_size().width - px(10.0 * scale),
                    px(46.0 * scale),
                );
                this.open_main_menu(pos, window, cx);
            }))
            .on_action(cx.listener(|_, _: &ToggleFullscreen, window, _| {
                window.toggle_fullscreen();
            }))
            .on_action(cx.listener(|this, _: &ViewGrid, _, cx| {
                this.active_mut().view_override = Some(ViewKind::Grid);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ViewList, _, cx| {
                this.active_mut().view_override = Some(ViewKind::List);
                cx.notify();
            }))
            .on_action(cx.listener(|_, _: &ToggleHidden, _, cx| {
                let st = &mut cx.global_mut::<AppState>().settings;
                st.show_hidden = !st.show_hidden;
                notify_all_windows_settings(cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                let view = this
                    .active()
                    .effective_view(&cx.global::<AppState>().settings);
                let s = &mut cx.global_mut::<AppState>().settings;
                match view {
                    ViewKind::Grid => s.grid_zoom_level = (s.grid_zoom_level + 1).min(4),
                    ViewKind::List => s.list_zoom_level = (s.list_zoom_level + 1).min(2),
                }
                notify_all_windows_settings(cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                let view = this
                    .active()
                    .effective_view(&cx.global::<AppState>().settings);
                let s = &mut cx.global_mut::<AppState>().settings;
                match view {
                    ViewKind::Grid => s.grid_zoom_level = s.grid_zoom_level.saturating_sub(1),
                    ViewKind::List => s.list_zoom_level = s.list_zoom_level.saturating_sub(1),
                }
                notify_all_windows_settings(cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| {
                let view = this
                    .active()
                    .effective_view(&cx.global::<AppState>().settings);
                let s = &mut cx.global_mut::<AppState>().settings;
                match view {
                    ViewKind::Grid => s.grid_zoom_level = 2,
                    ViewKind::List => s.list_zoom_level = 1,
                }
                notify_all_windows_settings(cx);
            }))
            .on_action(cx.listener(|this, _: &NewFolder, window, cx| {
                this.open_new_folder_dialog(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenSelected, _, cx| {
                if let Some(first) = this.active().selected_entries().first().cloned() {
                    this.activate_entry(&first, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &RenameSelected, window, cx| {
                this.open_rename_dialog(window, cx);
            }))
            .on_action(cx.listener(|this, _: &CopySelected, _, cx| {
                this.copy_selection(ClipboardMode::Copy, cx);
            }))
            .on_action(cx.listener(|this, _: &CutSelected, _, cx| {
                this.copy_selection(ClipboardMode::Cut, cx);
            }))
            .on_action(cx.listener(|this, _: &PasteClipboard, _, cx| {
                this.paste_into_current(cx);
            }))
            .on_action(cx.listener(|this, _: &DuplicateSelected, _, cx| {
                this.duplicate_selection(cx);
            }))
            .on_action(cx.listener(|this, _: &UndoAction, _, cx| {
                this.perform_undo(cx);
            }))
            .on_action(cx.listener(|this, _: &RedoAction, _, cx| {
                this.perform_redo(cx);
            }))
            .on_action(cx.listener(|this, _: &SelectAllItems, _, cx| {
                this.active_mut().select_all();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &TrashSelected, _, cx| {
                this.trash_selection(cx);
            }))
            .on_action(cx.listener(|this, _: &DeletePermanentlySelected, _, cx| {
                let paths: Vec<PathBuf> = this
                    .active()
                    .selected_entries()
                    .into_iter()
                    .map(|e| e.path)
                    .collect();
                this.request_permanent_delete(paths, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowProperties, _, cx| {
                this.open_properties_modal(cx);
            }))
            .on_action(cx.listener(|_, _: &OpenPreferences, _, cx| {
                open_preferences_window(cx);
            }))
            .on_action(cx.listener(|_, _: &OpenShortcuts, _, cx| {
                open_shortcuts_window(cx);
            }))
            .on_action(cx.listener(|_, _: &OpenHelp, _, cx| {
                open_help_window(cx);
            }))
            .on_action(cx.listener(|_, _: &OpenAbout, _, cx| {
                open_about_window(cx);
            }))
            .relative()
            .size_full()
            .text_color(theme.text)
            .flex()
            .flex_row()
            .when(
                self.sidebar_resizing.is_some() || self.col_resizing.is_some(),
                |d| d.cursor(CursorStyle::ResizeLeftRight),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if this.sidebar_resizing.is_some() {
                    this.update_sidebar_resize(event.position.x, window, cx);
                } else if this.col_resizing.is_some() {
                    this.update_column_resize(event.position.x, window, cx);
                } else if this.rubber_band.is_some() {
                    this.update_rubber_band(event.position, cx);
                } else if let Some(start) = this.pathbar_drag_start {
                    if event.pressed_button == Some(MouseButton::Left) {
                        if (event.position.x - start.x).abs() >= px(4.0)
                            || (event.position.y - start.y).abs() >= px(4.0)
                        {
                            this.pathbar_drag_start = None;
                            window.start_window_move();
                        }
                    } else {
                        this.pathbar_drag_start = None;
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.pathbar_drag_start = None;
                    this.finish_sidebar_resize(cx);
                    this.finish_column_resize(cx);
                    this.finish_rubber_band(cx);
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.pathbar_drag_start = None;
                    this.finish_sidebar_resize(cx);
                    this.finish_column_resize(cx);
                    this.finish_rubber_band(cx);
                }),
            );

        let client_tiling = client_tiling(window);
        let corners = client_corner_radii(window);
        sync_linux_client_corners(window, corners);

        let mut content = div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .size_full()
            .flex()
            .flex_row()
            .overflow_hidden();

        if let Some(tiling) = client_tiling {
            content = apply_csd_border_and_radii(content, tiling, corners, theme.border);
        }

        let main_tl = if sidebar_visible {
            px(0.0)
        } else {
            corners.top_left
        };
        let main_bl = if sidebar_visible {
            px(0.0)
        } else {
            corners.bottom_left
        };

        content = content
            .when(sidebar_visible, |d| {
                d.child(self.render_sidebar(window, cx))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .bg(theme.view_bg)
                    .rounded_tl(main_tl)
                    .rounded_tr(corners.top_right)
                    .rounded_bl(main_bl)
                    .rounded_br(corners.bottom_right)
                    .flex()
                    .flex_col()
                    .child(self.render_headerbar(window, cx))
                    .when(self.tabs.len() > 1, |d| d.child(self.render_tab_bar(cx)))
                    .when(self.active().search_open, |d| {
                        d.child(self.render_search_bar(cx))
                    })
                    .when(matches!(self.active().place, PlaceKind::Trash), |d| {
                        d.child(self.render_trash_banner(cx))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .relative()
                            .on_children_prepainted({
                                let vb = self.view_bounds.clone();
                                move |bounds, _, _| {
                                    *vb.borrow_mut() = bounds.first().copied();
                                }
                            })
                            .child(match active_view {
                                ViewKind::Grid => self.render_grid_view(cx).into_any_element(),
                                ViewKind::List => self.render_list_view(cx).into_any_element(),
                            })
                            .children(self.render_rubber_band()),
                    )
                    .child(self.render_status_bar(window, cx)),
            );

        if let Some(toast) = self.toast.clone() {
            content = content.child(self.render_toast(&toast, window));
        }
        if let Some(modal) = self.modal.clone() {
            content = content.child(self.render_modal(&modal, cx));
        }

        root = root.child(content);

        if let Some(tiling) = client_tiling {
            root = root.children(render_resize_handles(tiling));
        }
        #[cfg(not(target_os = "macos"))]
        if let Some(menu) = self.render_popup_menu(window, cx) {
            root = root.child(menu);
        }

        root
    }
}

#[cfg(target_os = "macos")]
fn show_native_alert_sheet(window: &mut Window, title: &str, message: &str) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSAlert, NSAlertStyle, NSView};
    use objc2_foundation::NSString;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return;
    };
    // SAFETY: GPUI's AppKitWindowHandle.ns_view points to a valid NSView on the main thread.
    let ns_view = unsafe { appkit.ns_view.cast::<NSView>().as_ref() };
    let Some(ns_window) = ns_view.window() else {
        return;
    };

    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(message));
    alert.addButtonWithTitle(&NSString::from_str("OK"));
    alert.beginSheetModalForWindow_completionHandler(&ns_window, None);
}

#[cfg(test)]
mod tests {
    use super::{
        DraggedFiles, external_drag_payload_for_files, paths_can_drop_into_current_dir,
        paths_can_drop_onto_dir,
    };
    use std::path::PathBuf;

    #[test]
    fn drop_predicates_allow_external_and_block_self_or_same_parent() {
        let current_dir = PathBuf::from("/Users/test/Projects/preview");
        let desktop_file = vec![PathBuf::from("/Users/test/Desktop/shot.png")];
        assert!(paths_can_drop_onto_dir(&desktop_file, &current_dir));
        assert!(paths_can_drop_into_current_dir(&desktop_file, &current_dir));

        let same_parent_file = vec![PathBuf::from("/Users/test/Projects/preview/a.txt")];
        assert!(paths_can_drop_onto_dir(&same_parent_file, &current_dir));
        assert!(!paths_can_drop_into_current_dir(
            &same_parent_file,
            &current_dir
        ));

        let self_dir = vec![PathBuf::from("/Users/test/Projects")];
        assert!(!paths_can_drop_onto_dir(&self_dir, &current_dir));
        assert!(!paths_can_drop_into_current_dir(&self_dir, &current_dir));
    }

    #[test]
    fn external_drag_payload_preserves_existing_files_and_dirs() {
        let tmp = std::env::temp_dir().join("files_gpui_ext_drag_test");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).expect("create temp dir");
        let file = tmp.join("pic.png");
        std::fs::write(&file, b"png").expect("write temp file");
        let missing = tmp.join("missing.png");

        let dragged = DraggedFiles {
            paths: vec![tmp.clone(), file.clone(), missing],
        };
        let gpui::ExternalDragPayload::Files(payload) =
            external_drag_payload_for_files(&dragged).expect("non-empty payload");
        assert_eq!(payload.entries(), &[(tmp.clone(), true), (file, false)]);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn sidebar_auto_hides_below_narrow_viewport_threshold() {
        assert!(super::FilesWindow::is_narrow_viewport_width(640.0, 1.0));
        assert!(super::FilesWindow::is_narrow_viewport_width(739.0, 1.0));
        assert!(!super::FilesWindow::is_narrow_viewport_width(740.0, 1.0));
        assert!(!super::FilesWindow::is_narrow_viewport_width(960.0, 1.0));
        assert!(super::FilesWindow::is_narrow_viewport_width(900.0, 1.25));

        assert!(!super::FilesWindow::effective_sidebar_visible_for(
            true, true, false
        ));
        assert!(super::FilesWindow::effective_sidebar_visible_for(
            true, true, true
        ));
        assert!(super::FilesWindow::effective_sidebar_visible_for(
            true, false, false
        ));
        assert!(!super::FilesWindow::effective_sidebar_visible_for(
            false, false, true
        ));
    }
}
