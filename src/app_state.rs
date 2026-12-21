use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{
    App, Bounds, Global, KeyBinding, WeakEntity, WindowAppearance, WindowBounds, WindowKind,
    WindowOptions, actions, prelude::*, px, size,
};

use crate::config::{ColorScheme, Settings, UserDataStore};
use crate::fs_model::{FileEntry, PlaceKind};
use crate::fs_ops::{FileClipboard, UndoOp};
use crate::i18n::tr;
use crate::theme::AdwaitaTheme;
use crate::window::FilesWindow;

actions!(
    files_gpui,
    [
        NewTab,
        NewWindow,
        CloseTab,
        PrevTab,
        NextTab,
        GoBack,
        GoForward,
        GoUp,
        GoHome,
        Reload,
        FocusLocation,
        ToggleSearch,
        ToggleSidebar,
        ToggleMainMenu,
        ToggleFullscreen,
        ViewGrid,
        ViewList,
        ToggleHidden,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        NewFolder,
        OpenSelected,
        RenameSelected,
        CopySelected,
        CutSelected,
        PasteClipboard,
        DuplicateSelected,
        SelectAllItems,
        TrashSelected,
        DeletePermanentlySelected,
        UndoAction,
        RedoAction,
        ShowProperties,
        OpenPreferences,
        OpenShortcuts,
        OpenHelp,
        OpenAbout,
        QuitApp,
    ]
);

pub const HELP_REPO_URL: &str = "https://github.com/carlosxfelipe/files";

pub const APP_ID: &str = "org.gnome.Files";

pub fn is_secondary_modifier(modifiers: &gpui::Modifiers) -> bool {
    #[cfg(target_os = "macos")]
    {
        modifiers.platform
    }
    #[cfg(not(target_os = "macos"))]
    {
        modifiers.control
    }
}

pub fn base_window_options() -> WindowOptions {
    WindowOptions {
        app_id: Some(APP_ID.into()),
        ..Default::default()
    }
}

pub struct AppState {
    pub settings: Settings,
    pub user_data: UserDataStore,
    pub clipboard: Option<FileClipboard>,
    pub undo_stack: Vec<UndoOp>,
    pub redo_stack: Vec<UndoOp>,
    pub windows: Vec<WeakEntity<FilesWindow>>,
    #[cfg(target_os = "macos")]
    pub shortcuts_window: Option<gpui::WindowHandle<crate::dialogs::ShortcutsWindow>>,
    pub about_window: Option<gpui::WindowHandle<crate::dialogs::AboutWindow>>,
    pub properties_windows: HashMap<PathBuf, gpui::WindowHandle<crate::dialogs::PropertiesWindow>>,
    pub next_window_id: u64,
    pub next_tab_id: u64,
}

impl Global for AppState {}

impl AppState {
    pub fn new() -> Self {
        Self {
            settings: Settings::load(),
            user_data: UserDataStore::load(),
            clipboard: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            windows: Vec::new(),
            #[cfg(target_os = "macos")]
            shortcuts_window: None,
            about_window: None,
            properties_windows: HashMap::new(),
            next_window_id: 1,
            next_tab_id: 1,
        }
    }

    pub fn push_undo(&mut self, op: UndoOp) {
        self.undo_stack.push(op);
        if self.undo_stack.len() > 50 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn alloc_window_id(&mut self) -> u64 {
        let id = self.next_window_id;
        self.next_window_id += 1;
        id
    }

    pub fn alloc_tab_id(&mut self) -> u64 {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        id
    }

    pub fn theme_for(&self, appearance: WindowAppearance) -> AdwaitaTheme {
        AdwaitaTheme::for_appearance(self.settings.color_scheme, appearance)
    }

    pub fn prune_windows(&mut self) {
        self.windows.retain(|w| w.upgrade().is_some());
    }
}

pub fn apply_app_appearance(cx: &mut App) {
    let target = match cx.global::<AppState>().settings.color_scheme {
        ColorScheme::System => None,
        ColorScheme::Light => Some(WindowAppearance::Light),
        ColorScheme::Dark => Some(WindowAppearance::Dark),
    };
    cx.set_window_appearance(target);
}

pub fn refresh_all_windows_theme(cx: &mut App) {
    cx.defer(|cx| {
        #[cfg(target_os = "macos")]
        let shortcuts = cx.global::<AppState>().shortcuts_window.clone();
        let (weak_windows, about, props) = {
            let state = cx.global_mut::<AppState>();
            state.prune_windows();
            (
                state.windows.clone(),
                state.about_window.clone(),
                state.properties_windows.clone(),
            )
        };
        for weak in weak_windows {
            let _ = weak.update(cx, |win, cx| {
                win.on_settings_updated(cx);
            });
        }
        crate::preferences::sync_preferences_window(cx);
        crate::help::sync_help_window_appearance(cx);
        crate::visible_columns::sync_visible_columns_window(cx);
        #[cfg(target_os = "macos")]
        if let Some(shortcuts) = shortcuts {
            let _ = shortcuts.update(cx, |_, _, cx| {
                cx.notify();
            });
        }
        if let Some(about) = about {
            let _ = about.update(cx, |_, _, cx| {
                cx.notify();
            });
        }
        let mut stale_props = Vec::new();
        for (path, handle) in props {
            if handle.update(cx, |_, _, cx| cx.notify()).is_err() {
                stale_props.push(path);
            }
        }
        if !stale_props.is_empty() {
            let map = &mut cx.global_mut::<AppState>().properties_windows;
            for path in stale_props {
                map.remove(&path);
            }
        }
    });
}

/// Converts a design-pixel value (at 16px base rem) into `Rems` so the entire UI
/// scales uniformly when `window.rem_size()` changes for accessibility text scaling.
#[inline]
pub fn sp(px_val: f32) -> gpui::Rems {
    gpui::rems(px_val / 16.0)
}

#[inline]
pub fn ui_scale(window: &gpui::Window) -> f32 {
    f32::from(window.rem_size()) / 16.0
}

pub fn apply_window_text_scale(window: &mut gpui::Window, _cx: &App) {
    #[cfg(target_os = "linux")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};

        let is_wayland = matches!(
            window.window_handle().map(|h| h.as_raw()),
            Ok(RawWindowHandle::Wayland(_))
        );
        let current = crate::theme::current_system_text_scale_factor();
        let factor = if is_wayland {
            current
        } else {
            let baseline = if std::env::var_os("GPUI_X11_SCALE_FACTOR")
                .is_some_and(|v| !v.is_empty())
            {
                1.0
            } else {
                crate::theme::initial_text_scale_factor()
            };
            (current / baseline).clamp(0.4, 3.0)
        };
        let target_rem = 16.0 * factor;
        if (f32::from(window.rem_size()) - target_rem).abs() > 0.01 {
            window.set_rem_size(px(target_rem));
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = window;
}

pub fn refresh_all_windows_text_scale(cx: &mut App) {
    for handle in cx.windows() {
        let _ = handle.update(cx, |_, window, cx| {
            apply_window_text_scale(window, cx);
            window.refresh();
        });
    }
}

pub fn notify_all_windows_settings(cx: &mut App) {
    apply_app_appearance(cx);
    cx.global_mut::<AppState>().settings.save();
    refresh_all_windows_theme(cx);
}

pub fn notify_all_windows_user_data(cx: &mut App) {
    cx.defer(|cx| {
        let (weak_windows, props) = {
            let state = cx.global_mut::<AppState>();
            state.prune_windows();
            (state.windows.clone(), state.properties_windows.clone())
        };
        for weak in weak_windows {
            let _ = weak.update(cx, |win, cx| {
                win.on_user_data_updated(cx);
            });
        }
        let mut stale_props = Vec::new();
        for (path, handle) in props {
            if handle
                .update(cx, |win, _, cx| win.refresh_star_from_state(cx))
                .is_err()
            {
                stale_props.push(path);
            }
        }
        if !stale_props.is_empty() {
            let map = &mut cx.global_mut::<AppState>().properties_windows;
            for path in stale_props {
                map.remove(&path);
            }
        }
    });
}

pub fn files_window_options(cx: &App) -> WindowOptions {
    let settings = &cx.global::<AppState>().settings;
    let w = settings.window_width.clamp(640.0, 2400.0);
    let h = settings.window_height.clamp(420.0, 1600.0);
    let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(640.0), px(420.0))),
        kind: WindowKind::Normal,
        titlebar: Some(gpui::TitlebarOptions {
            title: None,
            appears_transparent: true,
            #[cfg(target_os = "macos")]
            traffic_light_position: Some(gpui::point(px(14.0), px(16.0))),
            #[cfg(not(target_os = "macos"))]
            traffic_light_position: None,
        }),
        app_owns_titlebar_drag: true,
        #[cfg(target_os = "linux")]
        window_decorations: Some(gpui::WindowDecorations::Client),
        #[cfg(target_os = "macos")]
        window_background: gpui::WindowBackgroundAppearance::Blurred,
        #[cfg(target_os = "linux")]
        window_background: gpui::WindowBackgroundAppearance::Transparent,
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        window_background: gpui::WindowBackgroundAppearance::Opaque,
        ..base_window_options()
    }
}

pub fn spawn_new_window(initial_place: PlaceKind, select_path: Option<PathBuf>, cx: &mut App) {
    let options = files_window_options(cx);
    let win_id = cx.global_mut::<AppState>().alloc_window_id();
    let task = cx.open_window(options, move |window, cx| {
        window.set_window_title(tr("Files"));
        apply_window_text_scale(window, cx);
        cx.new(|cx| FilesWindow::new(win_id, initial_place, select_path, window, cx))
    });
    cx.spawn(async move |cx| {
        match task.await {
            Ok(handle) => {
                let _ = cx.update(|cx| {
                    if let Ok(entity) = handle.update(cx, |_, _, cx| cx.entity().downgrade()) {
                        let state = cx.global_mut::<AppState>();
                        state.prune_windows();
                        state.windows.push(entity);
                    }
                });
            }
            Err(err) => {
                eprintln!("files: failed to open window: {err:#}");
            }
        }
    })
    .detach();
}

pub fn activate_and_deminiaturize(window: &mut gpui::Window) {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::NSView;
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};

        if let Ok(handle) = window.window_handle()
            && let RawWindowHandle::AppKit(appkit) = handle.as_raw()
        {
            // SAFETY: GPUI's AppKitWindowHandle.ns_view points to a valid NSView on the main thread.
            let ns_view = unsafe { appkit.ns_view.cast::<NSView>().as_ref() };
            if let Some(ns_window) = ns_view.window()
                && ns_window.isMiniaturized()
            {
                ns_window.deminiaturize(None);
            }
        }
    }
    window.activate_window();
}

pub fn open_preferences_window(cx: &mut App) {
    crate::preferences::open_native_preferences_window(cx);
}

pub fn open_shortcuts_window(cx: &mut App) {
    #[cfg(target_os = "macos")]
    {
        if let Some(handle) = cx.global::<AppState>().shortcuts_window.clone()
            && handle
                .update(cx, |_, window, _| {
                    activate_and_deminiaturize(window);
                })
                .is_ok()
        {
            return;
        }
        let bounds = Bounds::centered(None, size(px(520.0), px(620.0)), cx);
        let task = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(440.0), px(460.0))),
                kind: WindowKind::Normal,
                ..base_window_options()
            },
            |window, cx| {
                window.set_window_title(tr("Keyboard Shortcuts"));
                apply_window_text_scale(window, cx);
                cx.new(|cx| crate::dialogs::ShortcutsWindow::new(window, cx))
            },
        );
        cx.spawn(async move |cx| {
            if let Ok(handle) = task.await {
                let _ = cx.update(|cx| {
                    cx.global_mut::<AppState>().shortcuts_window = Some(handle);
                });
            }
        })
        .detach();
    }
    #[cfg(not(target_os = "macos"))]
    {
        crate::preferences::open_shortcuts_in_preferences(cx);
    }
}

pub fn open_help_window(cx: &mut App) {
    crate::help::open_native_help_window(cx);
}

pub fn open_about_window(cx: &mut App) {
    if let Some(handle) = cx.global::<AppState>().about_window.clone()
        && handle
            .update(cx, |_, window, _| {
                activate_and_deminiaturize(window);
            })
            .is_ok()
    {
        return;
    }
    let bounds = Bounds::centered(None, size(px(420.0), px(340.0)), cx);
    let task = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            kind: WindowKind::Normal,
            is_resizable: false,
            ..base_window_options()
        },
        |window, cx| {
            window.set_window_title(tr("About Files"));
            apply_window_text_scale(window, cx);
            cx.new(|cx| crate::dialogs::AboutWindow::new(window, cx))
        },
    );
    cx.spawn(async move |cx| {
        if let Ok(handle) = task.await {
            let _ = cx.update(|cx| {
                cx.global_mut::<AppState>().about_window = Some(handle);
            });
        }
    })
    .detach();
}

pub fn open_properties_window(
    entry: FileEntry,
    parent_window: WeakEntity<FilesWindow>,
    cx: &mut App,
) {
    let key = entry.path.clone();
    if let Some(handle) = cx.global::<AppState>().properties_windows.get(&key).cloned()
        && handle
            .update(cx, |_, window, _| {
                activate_and_deminiaturize(window);
            })
            .is_ok()
    {
        return;
    }

    let bounds = Bounds::centered(None, size(px(440.0), px(590.0)), cx);
    let title = format!("{} — {}", entry.name, tr("Properties"));
    let task = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(380.0), px(480.0))),
            kind: WindowKind::Normal,
            is_resizable: false,
            #[cfg(target_os = "macos")]
            titlebar: Some(gpui::TitlebarOptions {
                title: None,
                appears_transparent: true,
                traffic_light_position: Some(gpui::point(px(14.0), px(15.0))),
            }),
            ..base_window_options()
        },
        move |window, cx| {
            window.set_window_title(&title);
            apply_window_text_scale(window, cx);
            cx.new(|cx| crate::dialogs::PropertiesWindow::new(entry, Some(parent_window), window, cx))
        },
    );
    cx.spawn(async move |cx| {
        if let Ok(handle) = task.await {
            let _ = cx.update(|cx| {
                cx.global_mut::<AppState>()
                    .properties_windows
                    .insert(key, handle);
            });
        }
    })
    .detach();
}

pub fn register_keybindings(cx: &mut App) {
    let mut bindings = vec![
        KeyBinding::new("f1", OpenHelp, None),
        KeyBinding::new("f2", RenameSelected, Some("FilesWindow")),
        KeyBinding::new("f5", Reload, Some("FilesWindow")),
        KeyBinding::new("f9", ToggleSidebar, Some("FilesWindow")),
        KeyBinding::new("f10", ToggleMainMenu, Some("FilesWindow")),
        KeyBinding::new("f11", ToggleFullscreen, Some("FilesWindow")),
        KeyBinding::new("alt-left", GoBack, Some("FilesWindow")),
        KeyBinding::new("alt-right", GoForward, Some("FilesWindow")),
        KeyBinding::new("alt-up", GoUp, Some("FilesWindow")),
        KeyBinding::new("shift-delete", DeletePermanentlySelected, Some("FilesWindow")),
        KeyBinding::new("ctrl-tab", NextTab, Some("FilesWindow")),
        KeyBinding::new("ctrl-shift-tab", PrevTab, Some("FilesWindow")),
        KeyBinding::new("ctrl-pagedown", NextTab, Some("FilesWindow")),
        KeyBinding::new("ctrl-pageup", PrevTab, Some("FilesWindow")),
    ];

    #[cfg(target_os = "macos")]
    bindings.extend([
        KeyBinding::new("cmd-t", NewTab, Some("FilesWindow")),
        KeyBinding::new("cmd-n", NewWindow, None),
        KeyBinding::new("cmd-w", CloseTab, Some("FilesWindow")),
        KeyBinding::new("cmd-l", FocusLocation, Some("FilesWindow")),
        KeyBinding::new("cmd-f", ToggleSearch, Some("FilesWindow")),
        KeyBinding::new("cmd-r", Reload, Some("FilesWindow")),
        KeyBinding::new("cmd-1", ViewGrid, Some("FilesWindow")),
        KeyBinding::new("cmd-2", ViewList, Some("FilesWindow")),
        KeyBinding::new("cmd-h", ToggleHidden, Some("FilesWindow")),
        KeyBinding::new("cmd-=", ZoomIn, Some("FilesWindow")),
        KeyBinding::new("cmd-+", ZoomIn, Some("FilesWindow")),
        KeyBinding::new("cmd--", ZoomOut, Some("FilesWindow")),
        KeyBinding::new("cmd-0", ZoomReset, Some("FilesWindow")),
        KeyBinding::new("cmd-shift-n", NewFolder, Some("FilesWindow")),
        KeyBinding::new("cmd-c", CopySelected, Some("FilesWindow && !TextInput")),
        KeyBinding::new("cmd-x", CutSelected, Some("FilesWindow && !TextInput")),
        KeyBinding::new("cmd-v", PasteClipboard, Some("FilesWindow && !TextInput")),
        KeyBinding::new("cmd-d", DuplicateSelected, Some("FilesWindow && !TextInput")),
        KeyBinding::new("cmd-z", UndoAction, Some("FilesWindow && !TextInput")),
        KeyBinding::new("cmd-shift-z", RedoAction, Some("FilesWindow && !TextInput")),
        KeyBinding::new("cmd-a", SelectAllItems, Some("FilesWindow && !TextInput")),
        KeyBinding::new("cmd-backspace", TrashSelected, Some("FilesWindow && !TextInput")),
        KeyBinding::new("cmd-i", ShowProperties, Some("FilesWindow")),
        KeyBinding::new("cmd-[", GoBack, Some("FilesWindow")),
        KeyBinding::new("cmd-]", GoForward, Some("FilesWindow")),
        KeyBinding::new("cmd-up", GoUp, Some("FilesWindow")),
        KeyBinding::new("cmd-shift-h", GoHome, Some("FilesWindow")),
        KeyBinding::new("cmd-shift-[", PrevTab, Some("FilesWindow")),
        KeyBinding::new("cmd-shift-]", NextTab, Some("FilesWindow")),
        KeyBinding::new("ctrl-cmd-f", ToggleFullscreen, Some("FilesWindow")),
        KeyBinding::new("cmd-,", OpenPreferences, None),
        KeyBinding::new("cmd-/", OpenShortcuts, None),
        KeyBinding::new("cmd-q", QuitApp, None),
    ]);

    #[cfg(not(target_os = "macos"))]
    bindings.extend([
        KeyBinding::new("ctrl-t", NewTab, Some("FilesWindow")),
        KeyBinding::new("ctrl-n", NewWindow, None),
        KeyBinding::new("ctrl-w", CloseTab, Some("FilesWindow")),
        KeyBinding::new("ctrl-l", FocusLocation, Some("FilesWindow")),
        KeyBinding::new("ctrl-f", ToggleSearch, Some("FilesWindow")),
        KeyBinding::new("ctrl-r", Reload, Some("FilesWindow")),
        KeyBinding::new("ctrl-1", ViewGrid, Some("FilesWindow")),
        KeyBinding::new("ctrl-2", ViewList, Some("FilesWindow")),
        KeyBinding::new("ctrl-h", ToggleHidden, Some("FilesWindow")),
        KeyBinding::new("ctrl-=", ZoomIn, Some("FilesWindow")),
        KeyBinding::new("ctrl-+", ZoomIn, Some("FilesWindow")),
        KeyBinding::new("ctrl--", ZoomOut, Some("FilesWindow")),
        KeyBinding::new("ctrl-0", ZoomReset, Some("FilesWindow")),
        KeyBinding::new("ctrl-shift-n", NewFolder, Some("FilesWindow")),
        KeyBinding::new("ctrl-c", CopySelected, Some("FilesWindow && !TextInput")),
        KeyBinding::new("ctrl-x", CutSelected, Some("FilesWindow && !TextInput")),
        KeyBinding::new("ctrl-v", PasteClipboard, Some("FilesWindow && !TextInput")),
        KeyBinding::new("ctrl-d", DuplicateSelected, Some("FilesWindow && !TextInput")),
        KeyBinding::new("ctrl-z", UndoAction, Some("FilesWindow && !TextInput")),
        KeyBinding::new("ctrl-shift-z", RedoAction, Some("FilesWindow && !TextInput")),
        KeyBinding::new("ctrl-y", RedoAction, Some("FilesWindow && !TextInput")),
        KeyBinding::new("ctrl-a", SelectAllItems, Some("FilesWindow && !TextInput")),
        KeyBinding::new("delete", TrashSelected, Some("FilesWindow && !TextInput")),
        KeyBinding::new("ctrl-i", ShowProperties, Some("FilesWindow")),
        KeyBinding::new("alt-enter", ShowProperties, Some("FilesWindow")),
        KeyBinding::new("alt-home", GoHome, Some("FilesWindow")),
        KeyBinding::new("ctrl-,", OpenPreferences, None),
        KeyBinding::new("ctrl-/", OpenShortcuts, None),
        KeyBinding::new("ctrl-?", OpenShortcuts, None),
        KeyBinding::new("ctrl-q", QuitApp, None),
    ]);

    cx.bind_keys(bindings);
}
