# Files (Rust + GPUI Fork of GNOME Nautilus) 📁🦀⚡

> **⚠️ THIS PROJECT IS CURRENTLY UNDER DEVELOPMENT.**

> **Note:** This repository ([github.com/carlosxfelipe/files](https://github.com/carlosxfelipe/files)) is a **Rust rewrite** using **[GPUI](https://gpui.rs)** (`gpui` + `gpui_platform`), inspired by [GNOME Files (Nautilus 51)](https://gitlab.gnome.org/GNOME/nautilus).

Built primarily for **macOS** (Metal + native AppKit integration), with **Linux** support (**Wayland & X11** via wgpu + GPUI Adwaita UI):

- **macOS (primary)**: Native `NSMenu` menus with system vibrancy, translucent sidebar blur, native AppKit dialogs, `QLPreviewPanel` Quick Look, `kqueue` directory watcher, `NSFileManager` Trash, Finder tags/icons, and live `NSColor` accent syncing.
- **Linux (Wayland & X11)**: Full GPUI Adwaita menus, dialogs, and Quick Look preview window, `inotify` directory watcher, FreeDesktop/XDG Trash (`~/.local/share/Trash` with original-path restore), `gio`/`umount` volume ejection, `ffmpegthumbnailer`/`ffmpeg` video thumbnails, and live GNOME accent color syncing (`gsettings`).
- **Windows**: Not yet supported.

## Screenshots

<p align="center">
  <img src="preview/light.png" alt="Files Light Theme (macOS)" width="49%">
  <img src="preview/dark.png" alt="Files Dark Theme (macOS)" width="49%">
</p>

## Features

- **GPU-Accelerated Adwaita UI & Native Platform Integration**: Hardware-rendered Adwaita Light/Dark/System themes (`gpui`) with **native macOS integration** (translucent sidebar blur, native `NSMenu` menus with Liquid Glass / vibrancy, live `NSColor` System Accent syncing, and native Quick Look via `QLPreviewPanel`) alongside **Linux (Wayland & X11) support** (GPUI Adwaita menus/dialogs/Quick Look preview, live GNOME accent color syncing via `gsettings`, `inotify` watching, and FreeDesktop XDG Trash).
- **Official Adwaita Assets, System Icons & Async Thumbnails**: Bundled scalable GNOME `adwaita-icon-theme` SVGs for folders and file types (with an optional **Use System Icons** toggle in **Preferences → Appearance** for native Linux FreeDesktop/MIME themes with live `gsettings` syncing or macOS `NSWorkspace` icons) alongside asynchronous image and video thumbnails in Grid View.
- **Resizable Translucent Sidebar**: Drag-to-resize (with double-click reset), mounted volume capacity bars, custom bookmarks, and context menus.
- **Fluid Selection, Drag & Drop & Conflict Resolution**: Marquee rubber-band and `Shift`+Arrow range selection, drag-and-drop onto folders/sidebar/Trash, and an interactive GNOME-style **File Conflict** dialog (_Replace_, _Skip_, _Rename_, _Apply to all_).
- **Multi-Tab Workspace & Async Indexing**: Tabbed browsing, breadcrumb/editable pathbar, async recursive search, virtual **Recent** & **Starred** views (folders with any Finder tag automatically appear and are marked as starred), and non-blocking recursive size calculation in **Properties**.
- **Upstream GNOME Translations (`po/*.po`)**: Compile-time localization extracted directly from GNOME Nautilus `.po` catalogs.

### Folder Customization

Personalize any folder directly from **Properties** (`⌘I`) by clicking its icon:

- **Folder Colors**: Choose from 9 Adwaita color swatches (_Blue_, _Teal_, _Green_, _Yellow_, _Orange_, _Red_, _Pink_, _Purple_, _Gray_) or follow your live macOS System Accent Color.
- **Custom Icons**: Pick from 28 bundled scalable Adwaita folder icons (automatically tinted to the folder's color), choose any local image (`PNG`, `JPG`, `WebP`, `GIF`, `BMP`, `ICO`, `ICNS`, `SVG`, `TIFF`, `HEIC`), or drag and drop an image onto the icon in Properties.
- **Clean Storage & Finder Compatibility**: Customizations are stored cleanly in `user_data.json` without cluttering Git repositories or project folders, while existing macOS Finder custom icons (`Icon\r`) are also detected and rendered automatically. When **Use System Icons** is enabled in **Preferences → Appearance**, automatic folder-name icons (such as `typescript`, `python`, etc.) are disabled in favor of native OS icons.

<p align="center">
  <img src="preview/custom-folders.png" alt="Files — Custom Folder Colors and Icons" width="75%">
</p>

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

> **Note:** On newer Homebrew versions (6.0+), third-party taps require explicit trust before Homebrew loads their casks. If Homebrew reports that tap trust is required, trust this cask first (or trust the entire tap with `brew trust carlosxfelipe/tap`) and re-run the install command:
>
> ```bash
> brew trust --cask carlosxfelipe/tap/files
> ```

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

### Linux Dependencies

On Linux (Wayland or X11), ensure standard GPUI build libraries and a Vulkan-capable driver are installed:

```bash
# Debian / Ubuntu
sudo apt install build-essential pkg-config libxkbcommon-dev libxkbcommon-x11-dev libxcb1-dev libwayland-dev libx11-dev libfreetype-dev libfontconfig-dev libssl-dev
```

Optional runtime tools used when available: `zip` (folder/file compression), `ffmpegthumbnailer` or `ffmpeg` (video thumbnails), and `gio` (volume ejection).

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

### Packaging (Linux)

Build a portable `.tar.gz` bundle (with `install.sh`, `uninstall.sh`, `.desktop` entry, AppStream metadata, and icon), a `.deb` package, a `.rpm` package, and an `.AppImage` in `dist/`:

```bash
./build_linux.sh
```

Optional flags:

```bash
./build_linux.sh --no-deb       # Skip .deb package creation
./build_linux.sh --no-rpm       # Skip .rpm package creation
./build_linux.sh --no-tar       # Skip .tar.gz archive creation
./build_linux.sh --no-appimage  # Skip .AppImage package creation
./build_linux.sh --install      # Install locally into ~/.local
```

### CLI Options

```text
files [OPTIONS] [PATH|URI]
  -w, --new-window    Open a new window
  -s, --select        Open parent folder and select target file
```

## Star History

<a href="https://www.star-history.com/?repos=carlosxfelipe%2Ffiles&type=date&legend=top-left">
 <picture>
   <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/chart?repos=carlosxfelipe/files&type=date&theme=dark&legend=top-left" />
   <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/chart?repos=carlosxfelipe/files&type=date&legend=top-left" />
   <img alt="Star History Chart" src="https://api.star-history.com/chart?repos=carlosxfelipe/files&type=date&legend=top-left" />
 </picture>
</a>

## License

GPL-3.0-or-later (see [LICENSE](LICENSE)).
