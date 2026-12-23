mod app_state;
mod assets;
mod config;
mod conflict_dialog;
mod dialogs;
mod fs_model;
mod fs_ops;
mod help;
mod i18n;
mod input_dialog;
mod preferences;
mod progress;
mod quicklook;
mod search;
mod system_icons;
mod text_input;
mod theme;
mod thumbnails;
mod visible_columns;
mod watcher;
mod window;

use std::path::PathBuf;

use gpui::{App, Menu, MenuItem, SystemMenuType};
use gpui_platform::application;

use crate::app_state::{
    APP_ID, AppState, CloseTab, CopySelected, CutSelected, GoBack, GoForward, GoHome, GoUp,
    NewFolder, NewTab, NewWindow, OpenAbout, OpenHelp, OpenPreferences, OpenShortcuts,
    PasteClipboard, QuitApp, RedoAction, Reload, SelectAllItems, ToggleHidden, ToggleSidebar,
    UndoAction, ViewGrid, ViewList, ZoomIn, ZoomOut, ZoomReset, apply_app_appearance,
    open_about_window, open_help_window, open_preferences_window, open_shortcuts_window,
    register_keybindings, spawn_new_window,
};
use crate::assets::FilesAssets;
use crate::config::home_dir;
use crate::fs_model::PlaceKind;
use crate::i18n::tr;

struct CliOptions {
    place: PlaceKind,
    select_path: Option<PathBuf>,
}

fn parse_cli(args: &[String]) -> CliOptions {
    let mut target: Option<String> = None;
    let mut select_mode = false;

    for arg in args.iter().skip(1) {
        if arg == "-s" || arg == "--select" {
            select_mode = true;
        } else if arg == "-w" || arg == "--new-window" {
            continue;
        } else if !arg.starts_with('-') && target.is_none() {
            target = Some(arg.clone());
        }
    }

    let Some(raw) = target else {
        return CliOptions {
            place: PlaceKind::Directory(home_dir()),
            select_path: None,
        };
    };

    if raw == "trash://" || raw == "trash:///" {
        return CliOptions {
            place: PlaceKind::Trash,
            select_path: None,
        };
    }
    if raw == "recent://" || raw == "recent:///" {
        return CliOptions {
            place: PlaceKind::Recent,
            select_path: None,
        };
    }
    if raw == "starred://" || raw == "starred:///" {
        return CliOptions {
            place: PlaceKind::Starred,
            select_path: None,
        };
    }

    let stripped = raw.strip_prefix("file://").unwrap_or(&raw);
    let p = PathBuf::from(stripped);
    let abs = if p.is_absolute() {
        p
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| home_dir())
            .join(p)
    };

    if select_mode || abs.is_file() {
        let parent = abs.parent().map(PathBuf::from).unwrap_or_else(home_dir);
        CliOptions {
            place: PlaceKind::Directory(parent),
            select_path: Some(abs),
        }
    } else if abs.is_dir() {
        CliOptions {
            place: PlaceKind::Directory(abs),
            select_path: None,
        }
    } else {
        CliOptions {
            place: PlaceKind::Directory(home_dir()),
            select_path: None,
        }
    }
}

fn setup_app_menus(cx: &mut App) {
    cx.set_menus([
        Menu::new("Files").items([
            MenuItem::action(tr("About Files"), OpenAbout),
            MenuItem::separator(),
            MenuItem::action(tr("Preferences"), OpenPreferences),
            MenuItem::action(tr("Keyboard Shortcuts"), OpenShortcuts),
            MenuItem::action(tr("Help"), OpenHelp),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action(tr("Quit"), QuitApp),
        ]),
        Menu::new(tr("File")).items([
            MenuItem::action(tr("New Tab"), NewTab),
            MenuItem::action(tr("New Window"), NewWindow),
            MenuItem::action(tr("New Folder…"), NewFolder),
            MenuItem::separator(),
            MenuItem::action(tr("Close Tab"), CloseTab),
        ]),
        Menu::new(tr("Edit")).items([
            MenuItem::action(tr("Undo"), UndoAction),
            MenuItem::action(tr("Redo"), RedoAction),
            MenuItem::separator(),
            MenuItem::action(tr("Cut"), CutSelected),
            MenuItem::action(tr("Copy"), CopySelected),
            MenuItem::action(tr("Paste"), PasteClipboard),
            MenuItem::separator(),
            MenuItem::action(tr("Select All"), SelectAllItems),
        ]),
        Menu::new(tr("View")).items([
            MenuItem::action(tr("Grid View"), ViewGrid),
            MenuItem::action(tr("List View"), ViewList),
            MenuItem::separator(),
            MenuItem::action(tr("Show Hidden Files"), ToggleHidden),
            MenuItem::action(tr("Toggle Sidebar"), ToggleSidebar),
            MenuItem::action(tr("Reload"), Reload),
            MenuItem::separator(),
            MenuItem::action(tr("Zoom In"), ZoomIn),
            MenuItem::action(tr("Zoom Out"), ZoomOut),
            MenuItem::action(tr("Reset Zoom"), ZoomReset),
        ]),
        Menu::new(tr("Go")).items([
            MenuItem::action(tr("Back"), GoBack),
            MenuItem::action(tr("Forward"), GoForward),
            MenuItem::action(tr("Parent Folder"), GoUp),
            MenuItem::action(tr("Home"), GoHome),
        ]),
    ]);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cli = parse_cli(&args);

    let app = application().with_assets(FilesAssets);
    app.on_reopen(|cx| {
        let windows = cx.windows();
        if windows.is_empty() {
            spawn_new_window(PlaceKind::Directory(home_dir()), None, cx);
        } else {
            for handle in windows {
                let _ = handle.update(cx, |_, window, _| {
                    app_state::activate_and_deminiaturize(window);
                });
            }
        }
        cx.activate(true);
    });
    app.run(move |cx: &mut App| {
        cx.set_app_identity(APP_ID, "Files");
        cx.set_global(AppState::new());
        apply_app_appearance(cx);
        let (tx, rx) = async_channel::unbounded();
        crate::theme::observe_system_colors(tx);
        cx.spawn(async move |cx| {
            while let Ok(event) = rx.recv().await {
                let _ = cx.update(|cx| match event {
                    crate::theme::SystemAppearanceEvent::AccentColorChanged
                    | crate::theme::SystemAppearanceEvent::IconThemeChanged => {
                        app_state::refresh_all_windows_theme(cx);
                    }
                    crate::theme::SystemAppearanceEvent::TextScaleChanged => {
                        app_state::refresh_all_windows_text_scale(cx);
                    }
                });
            }
        })
        .detach();
        cx.on_text_scale_factor_change(|cx| {
            #[cfg(target_os = "linux")]
            crate::theme::set_cached_text_scale_factor(cx.text_scale_factor());
            app_state::refresh_all_windows_text_scale(cx);
        })
        .detach();
        register_keybindings(cx);
        setup_app_menus(cx);

        cx.on_action(|_: &NewWindow, cx| {
            spawn_new_window(PlaceKind::Directory(home_dir()), None, cx);
        });
        cx.on_action(|_: &OpenPreferences, cx| open_preferences_window(cx));
        cx.on_action(|_: &OpenShortcuts, cx| open_shortcuts_window(cx));
        cx.on_action(|_: &OpenHelp, cx| open_help_window(cx));
        cx.on_action(|_: &OpenAbout, cx| open_about_window(cx));
        cx.on_action(|_: &QuitApp, cx| cx.quit());

        let initial_place = cli.place.clone();
        let select_path = cli.select_path.clone();

        spawn_new_window(initial_place, select_path, cx);
        cx.activate(true);
    });
}
