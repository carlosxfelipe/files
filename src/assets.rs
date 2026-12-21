use std::borrow::Cow;

use anyhow::Result;
use gpui::{AssetSource, SharedString};

pub struct FilesAssets;

const ICONS: &[(&str, &[u8])] = &[
    (
        "icons/apps.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"><rect x="2.2" y="2.2" width="4.6" height="4.6" rx="1"/><rect x="9.2" y="2.2" width="4.6" height="4.6" rx="1"/><rect x="2.2" y="9.2" width="4.6" height="4.6" rx="1"/><rect x="9.2" y="9.2" width="4.6" height="4.6" rx="1"/></svg>"#,
    ),
    (
        "icons/eject.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="currentColor"><path d="M8 3.2L12.6 9H3.4L8 3.2zM3.2 11h9.6a.6.6 0 0 1 0 1.2H3.2a.6.6 0 0 1 0-1.2z"/></svg>"#,
    ),
    (
        "icons/spinner.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none"><circle cx="8" cy="8" r="6" stroke="currentColor" stroke-opacity="0.22" stroke-width="2"/><path d="M8 2a6 6 0 0 1 6 6" stroke="currentColor" stroke-width="2" stroke-linecap="round"/></svg>"#,
    ),
    (
        "icons/app.svg",
        include_bytes!("../data/icons/hicolor/scalable/apps/org.gnome.Nautilus.svg"),
    ),
    // Official GNOME Adwaita full-color scalable places
    (
        "adwaita/places/folder.svg",
        include_bytes!("../data/icons/adwaita/places/folder.svg"),
    ),
    (
        "adwaita/places/folder-documents.svg",
        include_bytes!("../data/icons/adwaita/places/folder-documents.svg"),
    ),
    (
        "adwaita/places/folder-download.svg",
        include_bytes!("../data/icons/adwaita/places/folder-download.svg"),
    ),
    (
        "adwaita/places/folder-music.svg",
        include_bytes!("../data/icons/adwaita/places/folder-music.svg"),
    ),
    (
        "adwaita/places/folder-pictures.svg",
        include_bytes!("../data/icons/adwaita/places/folder-pictures.svg"),
    ),
    (
        "adwaita/places/folder-projects.svg",
        include_bytes!("../data/icons/adwaita/places/folder-projects.svg"),
    ),
    (
        "adwaita/places/folder-flutter.svg",
        include_bytes!("../data/icons/adwaita/places/folder-flutter.svg"),
    ),
    (
        "adwaita/places/folder-go.svg",
        include_bytes!("../data/icons/adwaita/places/folder-go.svg"),
    ),
    (
        "adwaita/places/folder-js.svg",
        include_bytes!("../data/icons/adwaita/places/folder-js.svg"),
    ),
    (
        "adwaita/places/folder-ts.svg",
        include_bytes!("../data/icons/adwaita/places/folder-ts.svg"),
    ),
    (
        "adwaita/places/folder-python.svg",
        include_bytes!("../data/icons/adwaita/places/folder-python.svg"),
    ),
    (
        "adwaita/places/folder-java.svg",
        include_bytes!("../data/icons/adwaita/places/folder-java.svg"),
    ),
    (
        "adwaita/places/folder-rust.svg",
        include_bytes!("../data/icons/adwaita/places/folder-rust.svg"),
    ),
    (
        "adwaita/places/folder-android.svg",
        include_bytes!("../data/icons/adwaita/places/folder-android.svg"),
    ),
    (
        "adwaita/places/folder-csharp.svg",
        include_bytes!("../data/icons/adwaita/places/folder-csharp.svg"),
    ),
    (
        "adwaita/places/folder-cpp.svg",
        include_bytes!("../data/icons/adwaita/places/folder-cpp.svg"),
    ),
    (
        "adwaita/places/folder-php.svg",
        include_bytes!("../data/icons/adwaita/places/folder-php.svg"),
    ),
    (
        "adwaita/places/folder-ruby.svg",
        include_bytes!("../data/icons/adwaita/places/folder-ruby.svg"),
    ),
    (
        "adwaita/places/folder-swift.svg",
        include_bytes!("../data/icons/adwaita/places/folder-swift.svg"),
    ),
    (
        "adwaita/places/folder-kotlin.svg",
        include_bytes!("../data/icons/adwaita/places/folder-kotlin.svg"),
    ),
    (
        "adwaita/places/folder-docker.svg",
        include_bytes!("../data/icons/adwaita/places/folder-docker.svg"),
    ),
    (
        "adwaita/places/folder-git.svg",
        include_bytes!("../data/icons/adwaita/places/folder-git.svg"),
    ),
    (
        "adwaita/places/folder-applications.svg",
        include_bytes!("../data/icons/adwaita/places/folder-applications.svg"),
    ),
    (
        "adwaita/places/folder-publicshare.svg",
        include_bytes!("../data/icons/adwaita/places/folder-publicshare.svg"),
    ),
    (
        "adwaita/places/folder-templates.svg",
        include_bytes!("../data/icons/adwaita/places/folder-templates.svg"),
    ),
    (
        "adwaita/places/folder-videos.svg",
        include_bytes!("../data/icons/adwaita/places/folder-videos.svg"),
    ),
    (
        "adwaita/places/user-desktop.svg",
        include_bytes!("../data/icons/adwaita/places/user-desktop.svg"),
    ),
    (
        "adwaita/places/user-home.svg",
        include_bytes!("../data/icons/adwaita/places/user-home.svg"),
    ),
    (
        "adwaita/places/user-trash.svg",
        include_bytes!("../data/icons/adwaita/places/user-trash.svg"),
    ),
    // Official GNOME Adwaita full-color scalable mimetypes
    (
        "adwaita/mimetypes/application-x-generic.svg",
        include_bytes!("../data/icons/adwaita/mimetypes/application-x-generic.svg"),
    ),
    (
        "adwaita/mimetypes/application-x-executable.svg",
        include_bytes!("../data/icons/adwaita/mimetypes/application-x-executable.svg"),
    ),
    (
        "adwaita/mimetypes/application-certificate.svg",
        include_bytes!("../data/icons/adwaita/mimetypes/application-certificate.svg"),
    ),
    (
        "adwaita/mimetypes/audio-x-generic.svg",
        include_bytes!("../data/icons/adwaita/mimetypes/audio-x-generic.svg"),
    ),
    (
        "adwaita/mimetypes/font-x-generic.svg",
        include_bytes!("../data/icons/adwaita/mimetypes/font-x-generic.svg"),
    ),
    (
        "adwaita/mimetypes/image-x-generic.svg",
        include_bytes!("../data/icons/adwaita/mimetypes/image-x-generic.svg"),
    ),
    (
        "adwaita/mimetypes/package-x-generic.svg",
        include_bytes!("../data/icons/adwaita/mimetypes/package-x-generic.svg"),
    ),
    (
        "adwaita/mimetypes/text-html.svg",
        include_bytes!("../data/icons/adwaita/mimetypes/text-html.svg"),
    ),
    (
        "adwaita/mimetypes/text-x-generic.svg",
        include_bytes!("../data/icons/adwaita/mimetypes/text-x-generic.svg"),
    ),
    (
        "adwaita/mimetypes/text-x-script.svg",
        include_bytes!("../data/icons/adwaita/mimetypes/text-x-script.svg"),
    ),
    (
        "adwaita/mimetypes/video-x-generic.svg",
        include_bytes!("../data/icons/adwaita/mimetypes/video-x-generic.svg"),
    ),
    (
        "adwaita/mimetypes/x-office-document.svg",
        include_bytes!("../data/icons/adwaita/mimetypes/x-office-document.svg"),
    ),
    (
        "adwaita/mimetypes/x-office-presentation.svg",
        include_bytes!("../data/icons/adwaita/mimetypes/x-office-presentation.svg"),
    ),
    (
        "adwaita/mimetypes/x-office-spreadsheet.svg",
        include_bytes!("../data/icons/adwaita/mimetypes/x-office-spreadsheet.svg"),
    ),
    // Official GNOME Adwaita symbolic icons (for sidebar & UI)
    (
        "icons/home.svg",
        include_bytes!("../data/icons/adwaita/symbolic/user-home-symbolic.svg"),
    ),
    (
        "icons/recent.svg",
        include_bytes!("../data/icons/adwaita/symbolic/document-open-recent-symbolic.svg"),
    ),
    (
        "icons/star.svg",
        include_bytes!("../data/icons/adwaita/symbolic/non-starred-symbolic.svg"),
    ),
    (
        "icons/star-filled.svg",
        include_bytes!("../data/icons/adwaita/symbolic/starred-symbolic.svg"),
    ),
    (
        "icons/trash.svg",
        include_bytes!("../data/icons/adwaita/symbolic/user-trash-symbolic.svg"),
    ),
    (
        "icons/drive.svg",
        include_bytes!("../data/icons/adwaita/symbolic/drive-harddisk-symbolic.svg"),
    ),
    (
        "icons/bookmark.svg",
        include_bytes!("../data/icons/adwaita/symbolic/user-bookmarks-symbolic.svg"),
    ),
    (
        "icons/folder.svg",
        include_bytes!("../data/icons/adwaita/symbolic/folder-symbolic.svg"),
    ),
    (
        "icons/folder-desktop.svg",
        include_bytes!("../data/icons/adwaita/symbolic/user-desktop-symbolic.svg"),
    ),
    (
        "icons/folder-documents.svg",
        include_bytes!("../data/icons/adwaita/symbolic/folder-documents-symbolic.svg"),
    ),
    (
        "icons/folder-download.svg",
        include_bytes!("../data/icons/adwaita/symbolic/folder-download-symbolic.svg"),
    ),
    (
        "icons/folder-music.svg",
        include_bytes!("../data/icons/adwaita/symbolic/folder-music-symbolic.svg"),
    ),
    (
        "icons/folder-pictures.svg",
        include_bytes!("../data/icons/adwaita/symbolic/folder-pictures-symbolic.svg"),
    ),
    (
        "icons/folder-videos.svg",
        include_bytes!("../data/icons/adwaita/symbolic/folder-videos-symbolic.svg"),
    ),
    // Headerbar & chrome symbolic UI icons
    (
        "icons/sidebar.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M2.5 2A1.5 1.5 0 0 0 1 3.5v9A1.5 1.5 0 0 0 2.5 14h11a1.5 1.5 0 0 0 1.5-1.5v-9A1.5 1.5 0 0 0 13.5 2h-11zm0 1.5H5.5v9H2.5v-9zm4.5 0h6.5v9H7v-9z"/></svg>"#,
    ),
    (
        "icons/back.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M9.7 2.5L4.2 8l5.5 5.5 1.06-1.06L6.32 8l4.44-4.44L9.7 2.5z"/></svg>"#,
    ),
    (
        "icons/forward.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M6.3 2.5L11.8 8l-5.5 5.5-1.06-1.06L9.68 8 5.24 3.56 6.3 2.5z"/></svg>"#,
    ),
    (
        "icons/up.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M8 3.2L2.5 8.7l1.06 1.06L7.25 6.07V13.5h1.5V6.07l3.69 3.69L13.5 8.7 8 3.2z"/></svg>"#,
    ),
    (
        "icons/down.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M8 12.8L2.5 7.3l1.06-1.06L7.25 9.93V2.5h1.5v7.43l3.69-3.69L13.5 7.3 8 12.8z"/></svg>"#,
    ),
    (
        "icons/minus.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M3 7.25h10v1.5H3z"/></svg>"#,
    ),
    (
        "icons/plus.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M7.25 3h1.5v4.25H13v1.5H8.75V13h-1.5V8.75H3v-1.5h4.25z"/></svg>"#,
    ),
    (
        "icons/search.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M6.75 2a4.75 4.75 0 1 0 2.9 8.51l3.42 3.42 1.06-1.06-3.42-3.42A4.75 4.75 0 0 0 6.75 2zm0 1.5a3.25 3.25 0 1 1 0 6.5 3.25 3.25 0 0 1 0-6.5z"/></svg>"#,
    ),
    (
        "icons/menu.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M2.5 3.75h11v1.5h-11v-1.5zm0 3.5h11v1.5h-11v-1.5zm0 3.5h11v1.5h-11v-1.5z"/></svg>"#,
    ),
    (
        "icons/close.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M4.22 3.16L8 6.94l3.78-3.78 1.06 1.06L9.06 8l3.78 3.78-1.06 1.06L8 9.06l-3.78 3.78-1.06-1.06L6.94 8 3.16 4.22l1.06-1.06z"/></svg>"#,
    ),
    (
        "icons/tab-new.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M4 1.5h8A2.5 2.5 0 0 1 14.5 4v8a2.5 2.5 0 0 1-2.5 2.5H4A2.5 2.5 0 0 1 1.5 12V4A2.5 2.5 0 0 1 4 1.5zm0 1.5a1 1 0 0 0-1 1v8a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1V4a1 1 0 0 0-1-1H4zm3.25 2h1.5v2.25H11v1.5H8.75V11h-1.5V8.75H5v-1.5h2.25V5z"/></svg>"#,
    ),
    (
        "icons/view-grid.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M2 2h5v5H2V2zm1.5 1.5v2h2v-2h-2zM9 2h5v5H9V2zm1.5 1.5v2h2v-2h-2zM2 9h5v5H2V9zm1.5 1.5v2h2v-2h-2zM9 9h5v5H9V9zm1.5 1.5v2h2v-2h-2z"/></svg>"#,
    ),
    (
        "icons/view-list.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M2 3h2v2H2V3zm4 .25h8v1.5H6v-1.5zM2 7h2v2H2V7zm4 .25h8v1.5H6v-1.5zM2 11h2v2H2v-2zm4 .25h8v1.5H6v-1.5z"/></svg>"#,
    ),
    (
        "icons/chevron-up.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M3.5 10.5L8 6l4.5 4.5-1.06 1.06L8 8.12l-3.44 3.44L3.5 10.5z"/></svg>"#,
    ),
    (
        "icons/chevron-down.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M3.5 5.5L8 10l4.5-4.5-1.06-1.06L8 7.88 4.56 4.44 3.5 5.5z"/></svg>"#,
    ),
    (
        "icons/chevron-right.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M5.5 3.5L10 8l-4.5 4.5-1.06-1.06L7.88 8 4.44 4.56 5.5 3.5z"/></svg>"#,
    ),
    (
        "icons/window-minimize.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M3.5 11.25h9v1.25h-9z"/></svg>"#,
    ),
    (
        "icons/window-maximize.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M3.5 3.5h9v9h-9v-9zm1.25 1.25v6.5h6.5v-6.5h-6.5z"/></svg>"#,
    ),
    (
        "icons/window-restore.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M5.5 2.5h8v8H12V3.75H5.5V2.5zm-3 3h8v8h-8v-8zm1.25 1.25v5.5h5.5v-5.5h-5.5z"/></svg>"#,
    ),
    (
        "icons/check.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M13.2 4.3L6.5 11 3.3 7.8l1.06-1.06L6.5 8.88l5.64-5.64L13.2 4.3z"/></svg>"#,
    ),
    (
        "icons/info.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zm0 2.75a.9.9 0 1 1 0 1.8.9.9 0 0 1 0-1.8zM7.25 7h1.5v4.75h-1.5V7z"/></svg>"#,
    ),
    (
        "icons/play.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M5 3.25l7.75 4.75L5 12.75V3.25z"/></svg>"#,
    ),
    (
        "icons/edit.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M11.65 1.85a1.5 1.5 0 0 1 2.12 0l.38.38a1.5 1.5 0 0 1 0 2.12L5.5 13l-3.25.75L3 10.5l8.65-8.65zm1.06 1.06a.25.25 0 0 0-.35 0l-.93.93 1.73 1.73.93-.93a.25.25 0 0 0 0-.35l-.38-.38-.38-.38-.62-.62zM4.2 11.15l-.4 1.05 1.05-.4 7.25-7.25-1.73-1.73-6.17 8.33z"/></svg>"#,
    ),
    (
        "icons/prefs-appearance.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M8 1.5a6.5 6.5 0 1 0 0 13 1.75 1.75 0 0 0 1.65-2.33 1.25 1.25 0 0 1 1.18-1.67H12a2.5 2.5 0 0 0 2.5-2.5A6.5 6.5 0 0 0 8 1.5zm-3.25 6a1 1 0 1 1 0-2 1 1 0 0 1 0 2zm2-2.75a1 1 0 1 1 0-2 1 1 0 0 1 0 2zm3.25 0a1 1 0 1 1 0-2 1 1 0 0 1 0 2zm2 2.75a1 1 0 1 1 0-2 1 1 0 0 1 0 2z"/></svg>"#,
    ),
    (
        "icons/quick-access.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M9.5 1.25L3 9h4.5l-1 5.75L13 7H8.5l1-5.75z"/></svg>"#,
    ),
    (
        "icons/settings.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M9.1 1.3a.75.75 0 0 0-.7-.5h-.8a.75.75 0 0 0-.7.5l-.32 1.12a5.3 5.3 0 0 0-1.24.51L4.38 2.38a.75.75 0 0 0-.88.14l-.56.56a.75.75 0 0 0-.14.88l.55.96c-.21.39-.39.8-.51 1.24L1.72 6.48a.75.75 0 0 0-.5.7v.8c0 .33.22.62.53.71l1.1.32c.12.44.3.85.51 1.24l-.55.96a.75.75 0 0 0 .14.88l.56.56c.24.24.6.29.88.14l.96-.55c.39.21.8.39 1.24.51l.32 1.12c.09.3.37.51.7.51h.8c.33 0 .61-.21.7-.51l.32-1.12c.44-.12.85-.3 1.24-.51l.96.55c.28.15.64.1.88-.14l.56-.56c.24-.24.29-.6.14-.88l-.55-.96c.21-.39.39-.8.51-1.24l1.1-.32a.75.75 0 0 0 .53-.71v-.8a.75.75 0 0 0-.5-.7l-1.12-.32a5.3 5.3 0 0 0-.51-1.24l.55-.96a.75.75 0 0 0-.14-.88l-.56-.56a.75.75 0 0 0-.88-.14l-.96.55a5.3 5.3 0 0 0-1.24-.51L9.1 1.3zM8 10.25a2.25 2.25 0 1 1 0-4.5 2.25 2.25 0 0 1 0 4.5z"/></svg>"#,
    ),
    (
        "icons/shortcuts.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M2 3.5A1.5 1.5 0 0 0 .5 5v6A1.5 1.5 0 0 0 2 12.5h12a1.5 1.5 0 0 0 1.5-1.5V5A1.5 1.5 0 0 0 14 3.5H2zm1 2.25h1.5v1.5H3v-1.5zm2.5 0H7v1.5H5.5v-1.5zm2.5 0h1.5v1.5H8v-1.5zm2.5 0H12v1.5h-1.5v-1.5zm-7.5 2.5h2.5v1.5H3v-1.5zm3.5 0h4v1.5h-4v-1.5zm5 0H13v1.5h-1.5v-1.5z"/></svg>"#,
    ),
    (
        "icons/help.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM0 8a8 8 0 1 1 16 0A8 8 0 0 1 0 8zm8-4a2.25 2.25 0 0 0-2.16 1.62.75.75 0 1 0 1.44.42A.75.75 0 0 1 8 5.5a.75.75 0 0 1 .48 1.33l-.67.55c-.36.3-.56.74-.56 1.2v.42a.75.75 0 0 0 1.5 0v-.42l.67-.55A2.25 2.25 0 0 0 8 4zm0 6.5a.9.9 0 1 0 0 1.8.9.9 0 0 0 0-1.8z"/></svg>"#,
    ),
    (
        "icons/open-link.svg",
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path fill="currentColor" d="M9.5 2a.75.75 0 0 0 0 1.5h1.94L6.72 8.22a.75.75 0 1 0 1.06 1.06l4.72-4.72V6.5a.75.75 0 0 0 1.5 0V2.75A.75.75 0 0 0 13.25 2H9.5zM3.5 4A1.5 1.5 0 0 0 2 5.5v7A1.5 1.5 0 0 0 3.5 14h7a1.5 1.5 0 0 0 1.5-1.5V9.25a.75.75 0 0 0-1.5 0v3.25h-7v-7h3.25a.75.75 0 0 0 0-1.5H3.5z"/></svg>"#,
    ),
];

pub const ADWAITA_FOLDER_ICONS: &[(&str, &str)] = &[
    ("adwaita/places/folder.svg", "Default"),
    ("adwaita/places/user-home.svg", "Home"),
    ("adwaita/places/user-desktop.svg", "Desktop"),
    ("adwaita/places/folder-documents.svg", "Documents"),
    ("adwaita/places/folder-download.svg", "Downloads"),
    ("adwaita/places/folder-pictures.svg", "Pictures"),
    ("adwaita/places/folder-music.svg", "Music"),
    ("adwaita/places/folder-videos.svg", "Videos"),
    ("adwaita/places/folder-publicshare.svg", "Public"),
    ("adwaita/places/folder-templates.svg", "Templates"),
    ("adwaita/places/folder-applications.svg", "Applications"),
    ("adwaita/places/folder-projects.svg", "Projects"),
    ("adwaita/places/folder-android.svg", "Android"),
    ("adwaita/places/folder-csharp.svg", "C#"),
    ("adwaita/places/folder-cpp.svg", "C++"),
    ("adwaita/places/folder-docker.svg", "Docker"),
    ("adwaita/places/folder-flutter.svg", "Flutter"),
    ("adwaita/places/folder-git.svg", "Git"),
    ("adwaita/places/folder-go.svg", "Go"),
    ("adwaita/places/folder-java.svg", "Java"),
    ("adwaita/places/folder-js.svg", "JavaScript"),
    ("adwaita/places/folder-kotlin.svg", "Kotlin"),
    ("adwaita/places/folder-php.svg", "PHP"),
    ("adwaita/places/folder-python.svg", "Python"),
    ("adwaita/places/folder-ruby.svg", "Ruby"),
    ("adwaita/places/folder-rust.svg", "Rust"),
    ("adwaita/places/folder-swift.svg", "Swift"),
    ("adwaita/places/folder-ts.svg", "TypeScript"),
];

pub fn resolve_adwaita_folder_icon(asset: &str) -> Option<&'static str> {
    ADWAITA_FOLDER_ICONS
        .iter()
        .find(|(path, _)| *path == asset)
        .map(|(path, _)| *path)
}

pub const FOLDER_COLOR_SWATCHES: &[(&str, &str, u32)] = &[
    ("3584e4", "Blue", 0x3584e4),
    ("2190a4", "Teal", 0x2190a4),
    ("2ec27e", "Green", 0x2ec27e),
    ("f5c211", "Yellow", 0xf5c211),
    ("e66100", "Orange", 0xe66100),
    ("e01b24", "Red", 0xe01b24),
    ("d56199", "Pink", 0xd56199),
    ("9141ac", "Purple", 0x9141ac),
    ("6e6d73", "Gray", 0x6e6d73),
];

fn find_static_icon(path: &str) -> Option<&'static [u8]> {
    ICONS.iter().find(|(p, _)| *p == path).map(|(_, b)| *b)
}

fn parse_themed_path(path: &str) -> Option<((u8, u8, u8), &str)> {
    let rest = path.strip_prefix("themed/")?;
    let (hex, inner) = rest.split_once('/')?;
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(((r, g, b), inner))
}

fn blend_hex(base: (u8, u8, u8), target: (u8, u8, u8), t: f32) -> String {
    let mix = |a: u8, b: u8| -> u8 {
        ((f32::from(a) * (1.0 - t) + f32::from(b) * t).clamp(0.0, 255.0)).round() as u8
    };
    format!(
        "#{:02x}{:02x}{:02x}",
        mix(base.0, target.0),
        mix(base.1, target.1),
        mix(base.2, target.2)
    )
}

fn recolor_folder_svg(bytes: &[u8], base: (u8, u8, u8)) -> Option<Vec<u8>> {
    let svg = std::str::from_utf8(bytes).ok()?;
    if !svg.contains("#438de6") && !svg.contains("#62a0ea") && !svg.contains("#a4caee") {
        return None;
    }

    let luma =
        (0.299 * f32::from(base.0) + 0.587 * f32::from(base.1) + 0.114 * f32::from(base.2)) / 255.0;
    let tab_dark_mix = if luma > 0.65 { 0.20 } else { 0.08 };
    let tab_hex = blend_hex(base, (0, 0, 0), tab_dark_mix);
    let edge_hex = blend_hex(base, (255, 255, 255), 0.20);
    let front_hex = blend_hex(base, (255, 255, 255), 0.56);
    let hi_left_hex = blend_hex(base, (255, 255, 255), 0.68);
    let hi_right_hex = blend_hex(base, (255, 255, 255), 0.63);

    let out = svg
        .replace("#438de6", &tab_hex)
        .replace("#62a0ea", &edge_hex)
        .replace("#a4caee", &front_hex)
        .replace("#afd4ff", &hi_left_hex)
        .replace("#c0d5ea", &hi_right_hex);
    Some(out.into_bytes())
}

impl AssetSource for FilesAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((rgb_tuple, inner)) = parse_themed_path(path) {
            if let Some(bytes) = find_static_icon(inner) {
                if let Some(recolored) = recolor_folder_svg(bytes, rgb_tuple) {
                    return Ok(Some(Cow::Owned(recolored)));
                }
                return Ok(Some(Cow::Borrowed(bytes)));
            }
            return Ok(None);
        }
        Ok(find_static_icon(path).map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONS
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(p, _)| SharedString::from(*p))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themed_folder_asset_recolors_adwaita_blue_palette() {
        let assets = FilesAssets;
        let bytes = assets
            .load("themed/af52de/adwaita/places/folder.svg")
            .unwrap()
            .expect("folder svg exists");
        let svg = std::str::from_utf8(&bytes).unwrap();
        assert!(!svg.contains("#438de6"));
        assert!(!svg.contains("#62a0ea"));
        assert!(!svg.contains("#a4caee"));
        assert!(svg.starts_with("<svg"));
    }
}
