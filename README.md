# Files (Rust + GPUI Fork of GNOME Nautilus) 📁🦀⚡

> **⚠️ THIS PROJECT IS CURRENTLY UNDER DEVELOPMENT.**

> **Note:** This repository ([github.com/carlosxfelipe/files](https://github.com/carlosxfelipe/files)) is a **macOS rewrite in Rust** using **[GPUI](https://gpui.rs)** (`gpui` + `gpui_platform`), inspired by [GNOME Files (Nautilus 51)](https://gitlab.gnome.org/GNOME/nautilus).

Built natively for **macOS** (Metal).

## Features

- **GPU-Accelerated Adwaita UI & macOS Native Integration**: Hardware-rendered Adwaita Light/Dark/System themes (`gpui`) with translucent macOS sidebar blur, **native macOS `NSMenu` menus** (Liquid Glass / native system vibrancy for context, sidebar, sort, and main menus), **live macOS System Accent Color syncing** (adapting UI accents and dynamically recoloring Adwaita folder SVGs), and **native Quick Look (`Space` via `QLPreviewPanel`)**.
- **Official Adwaita Assets & Async Thumbnails**: Bundled scalable GNOME `adwaita-icon-theme` SVGs for folders and file types alongside asynchronous image and video thumbnails in Grid View.
- **Resizable Translucent Sidebar**: Drag-to-resize (with double-click reset), mounted volume capacity bars, custom bookmarks, and context menus.
- **Fluid Selection, Drag & Drop & Conflict Resolution**: Marquee rubber-band and `Shift`+Arrow range selection, drag-and-drop onto folders/sidebar/Trash, and an interactive GNOME-style **File Conflict** dialog (_Replace_, _Skip_, _Rename_, _Apply to all_).
- **Multi-Tab Workspace & Async Indexing**: Tabbed browsing, breadcrumb/editable pathbar, async recursive search, virtual **Recent** & **Starred** views (folders with any Finder tag automatically appear and are marked as starred), and non-blocking recursive size calculation in **Properties**.
- **Upstream GNOME Translations (`po/*.po`)**: Compile-time localization extracted directly from GNOME Nautilus `.po` catalogs.

## Building and Running

```bash
# Type-check
cargo check

# Run unit tests
cargo test

# Run in debug or release mode
cargo run
cargo run --release
```

### Packaging (macOS)

Build a standalone `Files.app` bundle and `.dmg` disk image (with generated `app.icns` from `data/icons/hicolor/scalable/apps/org.gnome.Nautilus.svg` and ad-hoc `codesign`):

```bash
./build_mac.sh
```

Optional flags:

```bash
./build_mac.sh --no-dmg       # Only build Files.app
./build_mac.sh --universal    # Build universal binary (arm64 + x86_64)
```

### CLI Options

```text
files [OPTIONS] [PATH|URI]
  -w, --new-window    Open a new window
  -s, --select        Open parent folder and select target file
```

## License

GPL-3.0-or-later (see [LICENSE](LICENSE)).
