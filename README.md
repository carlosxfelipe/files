# Files (Rust + GPUI Fork of GNOME Nautilus) 📁🦀⚡

> **⚠️ THIS PROJECT IS CURRENTLY UNDER DEVELOPMENT.**

> **Note:** This repository ([github.com/carlosxfelipe/files](https://github.com/carlosxfelipe/files)) is a **macOS rewrite in Rust** using **[GPUI](https://gpui.rs)** (`gpui` + `gpui_platform`), inspired by [GNOME Files (Nautilus 51)](https://gitlab.gnome.org/GNOME/nautilus).

Built natively for **macOS** (Metal).

## Screenshots

<p align="center">
  <img src="preview/light.png" alt="Files Light Theme (macOS)" width="49%">
  <img src="preview/dark.png" alt="Files Dark Theme (macOS)" width="49%">
</p>

## Features

- **GPU-Accelerated Adwaita UI & macOS Native Integration**: Hardware-rendered Adwaita Light/Dark/System themes (`gpui`) with translucent macOS sidebar blur, **native macOS `NSMenu` menus** (Liquid Glass / native system vibrancy for context, sidebar, sort, and main menus), **live macOS System Accent Color syncing** (adapting UI accents and dynamically recoloring Adwaita folder SVGs), and **native Quick Look (`Space` via `QLPreviewPanel`)**.
- **Official Adwaita Assets & Async Thumbnails**: Bundled scalable GNOME `adwaita-icon-theme` SVGs for folders and file types alongside asynchronous image and video thumbnails in Grid View.
- **Resizable Translucent Sidebar**: Drag-to-resize (with double-click reset), mounted volume capacity bars, custom bookmarks, and context menus.
- **Fluid Selection, Drag & Drop & Conflict Resolution**: Marquee rubber-band and `Shift`+Arrow range selection, drag-and-drop onto folders/sidebar/Trash, and an interactive GNOME-style **File Conflict** dialog (_Replace_, _Skip_, _Rename_, _Apply to all_).
- **Multi-Tab Workspace & Async Indexing**: Tabbed browsing, breadcrumb/editable pathbar, async recursive search, virtual **Recent** & **Starred** views (folders with any Finder tag automatically appear and are marked as starred), and non-blocking recursive size calculation in **Properties**.
- **Upstream GNOME Translations (`po/*.po`)**: Compile-time localization extracted directly from GNOME Nautilus `.po` catalogs.

## Resource Usage Benchmark (macOS)

Live comparison sampled on macOS (`top` / `ps`) between **Files** (`target/release/files`) and **Finder** (`Finder.app`) while idle:

| Metric | **Files** (`target/release/files`) | **Finder** (`Finder.app`) |
| :--- | :--- | :--- |
| **Memory Footprint (`top` MEM)** | **60 MB** | 211 MB (~3.5× higher) |
| **RSS (`ps`)** | **83.9 MB** (85,904 KB / 1.0%) | 118.6 MB (121,424 KB / 1.4%) |
| **CPU (idle)** | **0.0%** | 0.0% – 1.1% |
| **Threads** | **7** | 8 |
| **Mach Ports** | **264** | 903 (~3.4× more) |

> Note: Finder also stays resident to manage Desktop, iCloud Drive, and system-wide integrations, whereas **Files** runs with ~**60 MB** real memory footprint in release mode even with GPU/Metal rendering (GPUI) active.

## Installation

### macOS (Homebrew)

```bash
brew install carlosxfelipe/tap/files
```

Or download the `.dmg` directly from [GitHub Releases](https://github.com/carlosxfelipe/files/releases). If you install the `.dmg` manually (without Homebrew), clear the macOS quarantine attribute before opening the app:

```bash
xattr -cr /Applications/Files.app
```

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
