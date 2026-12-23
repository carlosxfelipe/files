use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use parking_lot::RwLock;
use sysinfo::Disks;

use crate::config::{DateFormat, SortBy, home_dir, home_dir_ref};
use crate::i18n::tr;
use crate::search::SearchQuery;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceKind {
    Recent,
    Starred,
    Trash,
    Directory(PathBuf),
}

impl PlaceKind {
    pub fn title(&self) -> String {
        match self {
            PlaceKind::Recent => tr("Recent").to_string(),
            PlaceKind::Starred => tr("Starred").to_string(),
            PlaceKind::Trash => tr("Trash").to_string(),
            PlaceKind::Directory(path) => {
                if path == home_dir_ref() {
                    return tr("Home").to_string();
                }
                path.file_name()
                    .and_then(|n| n.to_str())
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| {
                        if path == Path::new("/") {
                            return tr("File System").to_string();
                        }
                        path.to_string_lossy().into_owned()
                    })
            }
        }
    }

    #[allow(dead_code)]
    pub fn as_path(&self) -> Option<&Path> {
        match self {
            PlaceKind::Directory(p) => Some(p.as_path()),
            PlaceKind::Trash => None,
            PlaceKind::Recent | PlaceKind::Starred => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileCategory {
    Folder,
    Image,
    Audio,
    Video,
    Code,
    Text,
    Archive,
    Pdf,
    Other,
}

impl FileCategory {
    pub fn type_label(self) -> &'static str {
        match self {
            FileCategory::Folder => tr("Folder"),
            FileCategory::Image => tr("Image"),
            FileCategory::Audio => tr("Audio"),
            FileCategory::Video => tr("Video"),
            FileCategory::Code => tr("Source Code"),
            FileCategory::Text => tr("Text Document"),
            FileCategory::Archive => tr("Archive"),
            FileCategory::Pdf => "PDF",
            FileCategory::Other => tr("File"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    #[allow(dead_code)]
    pub is_symlink: bool,
    pub is_hidden: bool,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
    pub created: Option<SystemTime>,
    pub owner: String,
    pub group: String,
    pub permissions_text: String,
    pub category: FileCategory,
    pub is_image_previewable: bool,
    pub is_starred: bool,
    pub is_macos_tagged: bool,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn plist_bytes_have_tags(bytes: &[u8]) -> bool {
    if bytes.starts_with(b"bplist00") {
        // Binary plist trailer is the last 32 bytes; minimum valid file is 8 + 32 = 40 bytes.
        if bytes.len() < 40 {
            return false;
        }
        let trailer = &bytes[bytes.len() - 32..];
        let offset_int_size = trailer[6] as usize;
        if !matches!(offset_int_size, 1 | 2 | 4 | 8) {
            return false;
        }
        let num_objects = u64::from_be_bytes(trailer[8..16].try_into().unwrap()) as usize;
        let top_object = u64::from_be_bytes(trailer[16..24].try_into().unwrap()) as usize;
        let offset_table_offset = u64::from_be_bytes(trailer[24..32].try_into().unwrap()) as usize;
        let trailer_start = bytes.len() - 32;
        if top_object >= num_objects {
            return false;
        }
        let Some(table_bytes) = num_objects.checked_mul(offset_int_size) else {
            return false;
        };
        let Some(table_end) = offset_table_offset.checked_add(table_bytes) else {
            return false;
        };
        if table_end > trailer_start {
            return false;
        }
        let entry_start = offset_table_offset + top_object * offset_int_size;
        let mut top_offset = 0usize;
        for &b in &bytes[entry_start..entry_start + offset_int_size] {
            top_offset = (top_offset << 8) | usize::from(b);
        }
        let Some(&marker) = bytes.get(top_offset) else {
            return false;
        };
        // 0xA0..=0xAF encodes an array; 0xA0 is an empty array.
        return (marker & 0xf0) == 0xa0 && marker != 0xa0;
    }
    if bytes.starts_with(b"<?xml") || bytes.starts_with(b"<plist") {
        return std::str::from_utf8(bytes).is_ok_and(|s| s.contains("<string>"));
    }
    !bytes.is_empty()
}

/// Returns true when `path` has at least one macOS Finder tag (`com.apple.metadata:_kMDItemUserTags`).
#[cfg(target_os = "macos")]
pub fn has_macos_folder_tag(path: &Path) -> bool {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let Ok(c_path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    const ATTR: &std::ffi::CStr = c"com.apple.metadata:_kMDItemUserTags";
    let mut stack_buf = [0u8; 512];
    let ret = unsafe {
        libc::getxattr(
            c_path.as_ptr(),
            ATTR.as_ptr(),
            stack_buf.as_mut_ptr().cast(),
            stack_buf.len(),
            0,
            0,
        )
    };
    if ret >= 0 {
        return plist_bytes_have_tags(&stack_buf[..ret as usize]);
    }
    let err = std::io::Error::last_os_error();
    if err.raw_os_error() != Some(libc::ERANGE) {
        return false;
    }
    let needed = unsafe {
        libc::getxattr(
            c_path.as_ptr(),
            ATTR.as_ptr(),
            std::ptr::null_mut(),
            0,
            0,
            0,
        )
    };
    if needed <= 0 {
        return false;
    }
    let mut heap_buf = vec![0u8; needed as usize];
    let ret2 = unsafe {
        libc::getxattr(
            c_path.as_ptr(),
            ATTR.as_ptr(),
            heap_buf.as_mut_ptr().cast(),
            heap_buf.len(),
            0,
            0,
        )
    };
    if ret2 <= 0 {
        return false;
    }
    plist_bytes_have_tags(&heap_buf[..ret2 as usize])
}

#[cfg(not(target_os = "macos"))]
pub fn has_macos_folder_tag(_path: &Path) -> bool {
    false
}

#[cfg(target_os = "macos")]
fn macos_tagged_folders() -> Vec<PathBuf> {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::process::Command;

    let Ok(output) = Command::new("/usr/bin/mdfind")
        .arg("-0")
        .arg("kMDItemUserTags == '*' && kMDItemContentTypeTree == 'public.folder'")
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    output
        .stdout
        .split(|&b| b == 0)
        .filter(|slice| !slice.is_empty())
        .map(|slice| PathBuf::from(OsStr::from_bytes(slice)))
        .collect()
}

#[cfg(not(target_os = "macos"))]
fn macos_tagged_folders() -> Vec<PathBuf> {
    Vec::new()
}

impl FileEntry {
    pub fn from_path(path: &Path, starred: &HashSet<PathBuf>) -> Option<Self> {
        let sym_meta = fs::symlink_metadata(path).ok()?;
        let is_symlink = sym_meta.file_type().is_symlink();
        let meta = if is_symlink {
            fs::metadata(path).unwrap_or(sym_meta)
        } else {
            sym_meta
        };

        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| path.to_string_lossy().into_owned());

        let is_dir = meta.is_dir();
        let is_hidden = is_entry_hidden(path, &name);
        let size = if is_dir { 0 } else { meta.len() };
        let modified = meta.modified().ok();
        let accessed = meta.accessed().ok();
        let created = meta.created().ok();
        let (owner, group) = format_owner_group(&meta);
        let permissions_text = format_permissions(&meta);
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        let category = if is_dir {
            FileCategory::Folder
        } else {
            classify_extension(&ext)
        };
        let is_image_previewable = !is_dir
            && size > 0
            && size <= 20 * 1024 * 1024
            && matches!(
                ext.as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico"
            );

        let is_macos_tagged = is_dir && has_macos_folder_tag(path);

        Some(Self {
            name,
            path: path.to_path_buf(),
            is_dir,
            is_symlink,
            is_hidden,
            size,
            modified,
            accessed,
            created,
            owner,
            group,
            permissions_text,
            category,
            is_image_previewable,
            is_starred: starred.contains(path) || is_macos_tagged,
            is_macos_tagged,
        })
    }

    pub fn adwaita_icon_path(&self) -> &'static str {
        self.adwaita_icon_path_inner(true)
    }

    pub fn plain_adwaita_icon_path(&self) -> &'static str {
        self.adwaita_icon_path_inner(false)
    }

    fn adwaita_icon_path_inner(&self, include_custom_folder_names: bool) -> &'static str {
        if self.is_dir {
            let home = home_dir_ref();
            if self.path == home {
                return "adwaita/places/user-home.svg";
            }
            if self.path.parent() == Some(home) {
                match self.name.as_str() {
                    "Desktop" => return "adwaita/places/user-desktop.svg",
                    "Documents" => return "adwaita/places/folder-documents.svg",
                    "Downloads" => return "adwaita/places/folder-download.svg",
                    "Music" => return "adwaita/places/folder-music.svg",
                    "Pictures" => return "adwaita/places/folder-pictures.svg",
                    "Videos" | "Movies" => return "adwaita/places/folder-videos.svg",
                    "Public" => return "adwaita/places/folder-publicshare.svg",
                    "Templates" => return "adwaita/places/folder-templates.svg",
                    "Projects" | "Desenvolvimento" if include_custom_folder_names => {
                        return "adwaita/places/folder-projects.svg";
                    }
                    _ => {}
                }
            }
            if !include_custom_folder_names {
                return "adwaita/places/folder.svg";
            }
            return match self.name.to_ascii_lowercase().as_str() {
                "flutter" | "dart" => "adwaita/places/folder-flutter.svg",
                "go" | "golang" => "adwaita/places/folder-go.svg",
                "javascript" | "js" | "node" | "nodejs" => "adwaita/places/folder-js.svg",
                "typescript" | "ts" => "adwaita/places/folder-ts.svg",
                "python" | "py" => "adwaita/places/folder-python.svg",
                "java" => "adwaita/places/folder-java.svg",
                "rust" | "rs" => "adwaita/places/folder-rust.svg",
                "android" | "androidstudioprojects" => "adwaita/places/folder-android.svg",
                "c#" | "csharp" | "dotnet" | ".net" => "adwaita/places/folder-csharp.svg",
                "c++" | "cpp" => "adwaita/places/folder-cpp.svg",
                "php" | "laravel" => "adwaita/places/folder-php.svg",
                "ruby" | "rb" | "rails" => "adwaita/places/folder-ruby.svg",
                "swift" | "ios" => "adwaita/places/folder-swift.svg",
                "kotlin" | "kt" => "adwaita/places/folder-kotlin.svg",
                "docker" | "containers" => "adwaita/places/folder-docker.svg",
                "git" | ".git" | "github" | ".github" | "gitlab" | "repos" => {
                    "adwaita/places/folder-git.svg"
                }
                "applications" | "aplicativos" => "adwaita/places/folder-applications.svg",
                "projects" | "projetos" | "development" | "dev" | "desenvolvimento" | "xcode" => {
                    "adwaita/places/folder-projects.svg"
                }
                _ => "adwaita/places/folder.svg",
            };
        }

        let ext = self
            .path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();

        match ext.as_str() {
            "html" | "htm" | "xhtml" | "xml" => "adwaita/mimetypes/text-html.svg",
            "csv" | "xls" | "xlsx" | "ods" | "numbers" => {
                "adwaita/mimetypes/x-office-spreadsheet.svg"
            }
            "ppt" | "pptx" | "odp" | "key" => "adwaita/mimetypes/x-office-presentation.svg",
            "pdf" | "doc" | "docx" | "odt" | "rtf" | "epub" | "pages" => {
                "adwaita/mimetypes/x-office-document.svg"
            }
            "ttf" | "otf" | "woff" | "woff2" => "adwaita/mimetypes/font-x-generic.svg",
            "pem" | "crt" | "cer" | "der" | "p12" | "pfx" => {
                "adwaita/mimetypes/application-certificate.svg"
            }
            "app" | "exe" | "msi" | "appimage" | "deb" | "rpm" => {
                "adwaita/mimetypes/application-x-executable.svg"
            }
            _ => match self.category {
                FileCategory::Folder => "adwaita/places/folder.svg",
                FileCategory::Image => "adwaita/mimetypes/image-x-generic.svg",
                FileCategory::Audio => "adwaita/mimetypes/audio-x-generic.svg",
                FileCategory::Video => "adwaita/mimetypes/video-x-generic.svg",
                FileCategory::Code => "adwaita/mimetypes/text-x-script.svg",
                FileCategory::Text => "adwaita/mimetypes/text-x-generic.svg",
                FileCategory::Pdf => "adwaita/mimetypes/x-office-document.svg",
                FileCategory::Archive => "adwaita/mimetypes/package-x-generic.svg",
                FileCategory::Other => "adwaita/mimetypes/application-x-generic.svg",
            },
        }
    }

    pub fn type_description(&self) -> String {
        if self.is_dir {
            return tr("Folder").to_string();
        }
        if let Some(ext) = self.path.extension().and_then(|e| e.to_str())
            && !ext.is_empty()
        {
            return format!(
                "{} (.{})",
                self.category.type_label(),
                ext.to_ascii_uppercase()
            );
        }
        self.category.type_label().to_string()
    }

    pub fn detailed_type_description(&self) -> String {
        if self.is_symlink {
            return format!("{} ({})", self.type_description(), tr("Link"));
        }
        self.type_description()
    }
}

fn cached_id_name(
    cache: &'static OnceLock<RwLock<HashMap<u32, String>>>,
    id: u32,
    lookup: impl FnOnce(u32) -> Option<String>,
) -> String {
    let map = cache.get_or_init(|| RwLock::new(HashMap::new()));
    if let Some(name) = map.read().get(&id) {
        return name.clone();
    }
    let name = lookup(id).unwrap_or_else(|| id.to_string());
    let mut guard = map.write();
    if guard.len() >= 2048 {
        guard.clear();
    }
    guard.insert(id, name.clone());
    name
}

fn format_owner_group(meta: &fs::Metadata) -> (String, String) {
    use std::ffi::CStr;
    use std::os::unix::fs::MetadataExt;

    static UID_CACHE: OnceLock<RwLock<HashMap<u32, String>>> = OnceLock::new();
    static GID_CACHE: OnceLock<RwLock<HashMap<u32, String>>> = OnceLock::new();

    let owner = cached_id_name(&UID_CACHE, meta.uid(), |uid| {
        let mut buf = [0i8; 1024];
        let mut pwd = std::mem::MaybeUninit::<libc::passwd>::uninit();
        let mut res = std::ptr::null_mut();
        let rc = unsafe {
            libc::getpwuid_r(uid, pwd.as_mut_ptr(), buf.as_mut_ptr(), buf.len(), &mut res)
        };
        if rc == 0 && !res.is_null() {
            let pwd = unsafe { pwd.assume_init() };
            (!pwd.pw_name.is_null()).then(|| {
                unsafe { CStr::from_ptr(pwd.pw_name) }
                    .to_string_lossy()
                    .into_owned()
            })
        } else {
            None
        }
    });

    let group = cached_id_name(&GID_CACHE, meta.gid(), |gid| {
        let mut buf = [0i8; 1024];
        let mut grp = std::mem::MaybeUninit::<libc::group>::uninit();
        let mut res = std::ptr::null_mut();
        let rc = unsafe {
            libc::getgrgid_r(gid, grp.as_mut_ptr(), buf.as_mut_ptr(), buf.len(), &mut res)
        };
        if rc == 0 && !res.is_null() {
            let grp = unsafe { grp.assume_init() };
            (!grp.gr_name.is_null()).then(|| {
                unsafe { CStr::from_ptr(grp.gr_name) }
                    .to_string_lossy()
                    .into_owned()
            })
        } else {
            None
        }
    });

    (owner, group)
}

pub(crate) fn is_entry_hidden(_path: &Path, name: &str) -> bool {
    name.starts_with('.') || name == "Icon\r"
}

fn classify_extension(ext: &str) -> FileCategory {
    match ext {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" | "tiff" | "avif"
        | "heic" => FileCategory::Image,
        "mp3" | "flac" | "wav" | "ogg" | "m4a" | "aac" | "opus" | "wma" => FileCategory::Audio,
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" | "flv" => FileCategory::Video,
        "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "h" | "cpp" | "hpp" | "go" | "java"
        | "rb" | "php" | "sh" | "zsh" | "bash" | "css" | "html" | "xml" | "json" | "yaml"
        | "yml" | "toml" | "sql" | "swift" | "kt" | "dart" => FileCategory::Code,
        "txt" | "md" | "markdown" | "rst" | "log" | "csv" | "rtf" | "ini" | "conf" => {
            FileCategory::Text
        }
        "pdf" => FileCategory::Pdf,
        "zip" | "tar" | "gz" | "xz" | "bz2" | "zst" | "7z" | "rar" | "dmg" | "iso" => {
            FileCategory::Archive
        }
        _ => FileCategory::Other,
    }
}

fn format_permissions(meta: &fs::Metadata) -> String {
    use std::os::unix::fs::PermissionsExt;
    let mode = meta.permissions().mode();
    let mut s = String::with_capacity(10);
    s.push(if meta.is_dir() { 'd' } else { '-' });
    for shift in [6, 3, 0] {
        let bits = (mode >> shift) & 0o7;
        s.push(if bits & 4 != 0 { 'r' } else { '-' });
        s.push(if bits & 2 != 0 { 'w' } else { '-' });
        s.push(if bits & 1 != 0 { 'x' } else { '-' });
    }
    s
}

pub fn load_place_entries(
    place: &PlaceKind,
    starred: &HashSet<PathBuf>,
    recent_paths: &[PathBuf],
) -> Result<Vec<FileEntry>, String> {
    match place {
        PlaceKind::Directory(dir) => load_directory_entries(dir, starred),
        PlaceKind::Starred => {
            let mut entries = Vec::new();
            let mut seen = HashSet::new();
            for p in starred {
                if seen.insert(p.clone())
                    && let Some(entry) = FileEntry::from_path(p, starred)
                {
                    entries.push(entry);
                }
            }
            let trash_dir = trash_files_dir();
            for p in macos_tagged_folders() {
                if let Some(ref td) = trash_dir
                    && p.starts_with(td)
                {
                    continue;
                }
                if seen.insert(p.clone())
                    && let Some(entry) = FileEntry::from_path(&p, starred)
                    && entry.is_dir
                    && entry.is_macos_tagged
                {
                    entries.push(entry);
                }
            }
            Ok(entries)
        }
        PlaceKind::Recent => {
            let mut entries = Vec::new();
            let mut seen = HashSet::new();
            for p in recent_paths {
                if seen.insert(p.clone())
                    && let Some(entry) = FileEntry::from_path(p, starred)
                {
                    entries.push(entry);
                }
            }
            // Also supplement with recently modified files in Home top-level folders
            if entries.len() < 30 {
                let home = home_dir();
                for sub in ["Desktop", "Documents", "Downloads", "Pictures"] {
                    let dir = home.join(sub);
                    if let Ok(rd) = fs::read_dir(&dir) {
                        for item in rd.flatten() {
                            let p = item.path();
                            if seen.insert(p.clone())
                                && let Some(entry) = FileEntry::from_path(&p, starred)
                                && !entry.is_hidden
                                && !entry.is_dir
                            {
                                entries.push(entry);
                            }
                        }
                    }
                }
                entries.sort_by(|a, b| b.modified.cmp(&a.modified));
                entries.truncate(60);
            }
            Ok(entries)
        }
        PlaceKind::Trash => load_trash_entries(starred),
    }
}

fn load_directory_entries(
    dir: &Path,
    starred: &HashSet<PathBuf>,
) -> Result<Vec<FileEntry>, String> {
    let rd = fs::read_dir(dir).map_err(|e| format!("{}: {}", dir.display(), e))?;
    let mut out = Vec::new();
    for item in rd.flatten() {
        if let Some(entry) = FileEntry::from_path(&item.path(), starred) {
            out.push(entry);
        }
    }
    Ok(out)
}

#[cfg(target_os = "linux")]
pub fn xdg_trash_base_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home_dir().join(".local").join("share"))
        .join("Trash")
}

#[cfg(target_os = "macos")]
pub fn trash_files_dir() -> Option<PathBuf> {
    let p = home_dir().join(".Trash");
    p.exists().then_some(p)
}

#[cfg(target_os = "linux")]
pub fn trash_files_dir() -> Option<PathBuf> {
    let p = xdg_trash_base_dir().join("files");
    p.exists().then_some(p)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn trash_files_dir() -> Option<PathBuf> {
    None
}

fn load_trash_entries(starred: &HashSet<PathBuf>) -> Result<Vec<FileEntry>, String> {
    let Some(trash_dir) = trash_files_dir() else {
        return Ok(Vec::new());
    };
    let rd = match fs::read_dir(&trash_dir) {
        Ok(r) => r,
        Err(_) => return Ok(Vec::new()),
    };
    let mut out = Vec::new();
    for item in rd.flatten() {
        let p = item.path();
        if let Some(entry) = FileEntry::from_path(&p, starred) {
            out.push(entry);
        }
    }
    Ok(out)
}

pub fn sort_and_filter_entries(
    entries: &[FileEntry],
    show_hidden: bool,
    filter_query: Option<&str>,
    sort_by: SortBy,
    descending: bool,
    folders_first: bool,
) -> Vec<FileEntry> {
    let needle = filter_query.and_then(SearchQuery::parse);
    let mut fold_buf = String::new();

    let mut out: Vec<FileEntry> = entries
        .iter()
        .filter(|e| show_hidden || !e.is_hidden)
        .filter(|e| {
            needle
                .as_ref()
                .is_none_or(|q| q.matches_with_buf(&e.name, &mut fold_buf))
        })
        .cloned()
        .collect();

    out.sort_by(|a, b| {
        if folders_first && a.is_dir != b.is_dir {
            return if a.is_dir {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }

        let ord = match sort_by {
            SortBy::Name => natural_cmp(&a.name, &b.name),
            SortBy::Size => a
                .size
                .cmp(&b.size)
                .then_with(|| natural_cmp(&a.name, &b.name)),
            SortBy::Type => a
                .type_description()
                .to_ascii_lowercase()
                .cmp(&b.type_description().to_ascii_lowercase())
                .then_with(|| natural_cmp(&a.name, &b.name)),
            SortBy::Modified => a
                .modified
                .cmp(&b.modified)
                .then_with(|| natural_cmp(&a.name, &b.name)),
        };
        if descending { ord.reverse() } else { ord }
    });

    out
}

pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ai = a.char_indices().peekable();
    let mut bi = b.char_indices().peekable();

    while let (Some(&(_, ac)), Some(&(_, bc))) = (ai.peek(), bi.peek()) {
        if ac.is_ascii_digit() && bc.is_ascii_digit() {
            let mut anum = String::new();
            while let Some(&(_, c)) = ai.peek() {
                if c.is_ascii_digit() {
                    anum.push(c);
                    ai.next();
                } else {
                    break;
                }
            }
            let mut bnum = String::new();
            while let Some(&(_, c)) = bi.peek() {
                if c.is_ascii_digit() {
                    bnum.push(c);
                    bi.next();
                } else {
                    break;
                }
            }
            let an = anum.trim_start_matches('0');
            let bn = bnum.trim_start_matches('0');
            let ord = an.len().cmp(&bn.len()).then_with(|| an.cmp(bn));
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            let al = ac.to_lowercase().next().unwrap_or(ac);
            let bl = bc.to_lowercase().next().unwrap_or(bc);
            if al != bl {
                return al.cmp(&bl);
            }
            ai.next();
            bi.next();
        }
    }

    a.len().cmp(&b.len())
}

pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{} B", bytes);
    }
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1000.0 && idx + 1 < UNITS.len() {
        val /= 1000.0;
        idx += 1;
    }
    if val >= 100.0 {
        format!("{:.0} {}", val, UNITS[idx])
    } else {
        format!("{:.1} {}", val, UNITS[idx])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SimpleDateTime {
    year: i32,
    month: u8, // 1..=12
    day: u8,   // 1..=31
    hour: u8,
    minute: u8,
}

fn to_local_datetime(unix_secs: i64) -> SimpleDateTime {
    let t = unix_secs as libc::time_t;
    let mut tm = std::mem::MaybeUninit::<libc::tm>::uninit();
    // SAFETY: `t` and `tm` are valid pointers for `localtime_r`.
    let ptr = unsafe { libc::localtime_r(&t, tm.as_mut_ptr()) };
    if !ptr.is_null() {
        // SAFETY: `localtime_r` initialized `tm`.
        let tm = unsafe { tm.assume_init() };
        return SimpleDateTime {
            year: tm.tm_year + 1900,
            month: (tm.tm_mon + 1) as u8,
            day: tm.tm_mday as u8,
            hour: tm.tm_hour as u8,
            minute: tm.tm_min as u8,
        };
    }
    // Howard Hinnant's civil-from-days algorithm (UTC fallback)
    let days = unix_secs.div_euclid(86_400);
    let secs_of_day = unix_secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
    SimpleDateTime {
        year,
        month: m as u8,
        day: d as u8,
        hour: (secs_of_day / 3600) as u8,
        minute: ((secs_of_day % 3600) / 60) as u8,
    }
}

pub fn format_timestamp(time: Option<SystemTime>, format: DateFormat) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let Some(t) = time else {
        return "—".to_string();
    };
    let Ok(dur) = t.duration_since(UNIX_EPOCH) else {
        return "—".to_string();
    };
    let dt = to_local_datetime(dur.as_secs() as i64);

    if format == DateFormat::Simple {
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_secs() as i64;
        let now = to_local_datetime(now_secs);
        let yday = to_local_datetime(now_secs - 86_400);

        if (dt.year, dt.month, dt.day) == (now.year, now.month, now.day) {
            return format!("{} {:02}:{:02}", tr("Today"), dt.hour, dt.minute);
        }
        if (dt.year, dt.month, dt.day) == (yday.year, yday.month, yday.day) {
            return format!("{} {:02}:{:02}", tr("Yesterday"), dt.hour, dt.minute);
        }
        let mon_name = MONTHS
            .get((dt.month as usize).saturating_sub(1))
            .copied()
            .unwrap_or("Jan");
        return format!("{:02} {} {}", dt.day, mon_name, dt.year);
    }

    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        dt.year, dt.month, dt.day, dt.hour, dt.minute
    )
}

#[derive(Debug, Clone)]
pub struct VolumeInfo {
    pub name: String,
    pub mount_point: Option<PathBuf>,
    pub device: Option<String>,
    pub total_bytes: u64,
    pub available_bytes: u64,
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_gio_mount_list(text: &str, mounted_devices: &HashSet<String>) -> Vec<VolumeInfo> {
    let mut out = Vec::new();
    let mut in_volume = false;
    let mut vol_indent: usize = 0;
    let mut name = String::new();
    let mut device: Option<String> = None;
    let mut can_mount = false;
    let mut has_mount = false;

    let flush = |in_volume: &mut bool,
                 name: &mut String,
                 device: &mut Option<String>,
                 can_mount: &mut bool,
                 has_mount: &mut bool,
                 out: &mut Vec<VolumeInfo>| {
        if *in_volume
            && *can_mount
            && !*has_mount
            && let Some(dev) = device.take()
            && !mounted_devices.contains(&dev)
        {
            let label = if name.trim().is_empty() {
                dev.clone()
            } else {
                name.trim().to_string()
            };
            out.push(VolumeInfo {
                name: label,
                mount_point: None,
                device: Some(dev),
                total_bytes: 0,
                available_bytes: 0,
            });
        }
        *in_volume = false;
        name.clear();
        *device = None;
        *can_mount = false;
        *has_mount = false;
    };

    for line in text.lines() {
        let indent = line.len() - line.trim_start().len();
        let trimmed = line.trim();

        if trimmed.starts_with("Drive(") {
            flush(
                &mut in_volume,
                &mut name,
                &mut device,
                &mut can_mount,
                &mut has_mount,
                &mut out,
            );
            continue;
        }
        if trimmed.starts_with("Volume(") {
            flush(
                &mut in_volume,
                &mut name,
                &mut device,
                &mut can_mount,
                &mut has_mount,
                &mut out,
            );
            in_volume = true;
            vol_indent = indent;
            if let Some((_, rest)) = trimmed.split_once("):") {
                name = rest.trim().to_string();
            }
            continue;
        }
        if !in_volume {
            continue;
        }
        if indent <= vol_indent {
            flush(
                &mut in_volume,
                &mut name,
                &mut device,
                &mut can_mount,
                &mut has_mount,
                &mut out,
            );
            continue;
        }
        if trimmed.starts_with("Mount(") {
            has_mount = true;
        } else if let Some(rest) = trimmed.strip_prefix("unix-device:") {
            let dev = rest.trim().trim_matches('\'').trim_matches('"').to_string();
            if !dev.is_empty() {
                device = Some(dev);
            }
        } else if trimmed == "can_mount=1" {
            can_mount = true;
        }
    }

    flush(
        &mut in_volume,
        &mut name,
        &mut device,
        &mut can_mount,
        &mut has_mount,
        &mut out,
    );
    out
}

#[cfg(target_os = "linux")]
fn linux_mounted_devices() -> HashSet<String> {
    let mut set = HashSet::new();
    if let Ok(content) = fs::read_to_string("/proc/mounts") {
        for line in content.lines() {
            if let Some(dev) = line.split_whitespace().next()
                && dev.starts_with("/dev/")
            {
                set.insert(dev.to_string());
                if let Ok(canon) = fs::canonicalize(dev) {
                    set.insert(canon.to_string_lossy().into_owned());
                }
            }
        }
    }
    set
}

#[cfg(target_os = "linux")]
fn linux_unmounted_volumes(mounted_devices: &HashSet<String>) -> Vec<VolumeInfo> {
    if let Ok(out) = std::process::Command::new("gio")
        .args(["mount", "-li"])
        .output()
        && out.status.success()
    {
        let text = String::from_utf8_lossy(&out.stdout);
        return parse_gio_mount_list(&text, mounted_devices);
    }

    // Fallback when `gio` (GVfs) is not installed: query `lsblk`.
    let Ok(out) = std::process::Command::new("lsblk")
        .args(["-J", "-b", "-o", "PATH,LABEL,FSTYPE,SIZE,MOUNTPOINT,TYPE"])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return Vec::new();
    };

    fn collect(
        node: &serde_json::Value,
        mounted_devices: &HashSet<String>,
        out: &mut Vec<VolumeInfo>,
    ) {
        if let Some(children) = node.get("children").and_then(|c| c.as_array()) {
            for child in children {
                collect(child, mounted_devices, out);
            }
        }
        let kind = node.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let mp = node
            .get("mountpoint")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty());
        let fstype = node.get("fstype").and_then(|v| v.as_str()).unwrap_or("");
        let path = node.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let size = node.get("size").and_then(|v| v.as_u64()).unwrap_or(0);

        let is_user_fs = matches!(
            fstype,
            "ext4"
                | "ext3"
                | "ext2"
                | "btrfs"
                | "xfs"
                | "ntfs"
                | "ntfs3"
                | "vfat"
                | "exfat"
                | "f2fs"
                | "hfsplus"
                | "apfs"
                | "zfs"
        );
        if kind == "part"
            && mp.is_none()
            && is_user_fs
            && !path.is_empty()
            && !mounted_devices.contains(path)
            && size >= 64 * 1024 * 1024
        {
            let label = node
                .get("label")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("{} {}", format_size(size), tr("Volume")));
            out.push(VolumeInfo {
                name: label,
                mount_point: None,
                device: Some(path.to_string()),
                total_bytes: size,
                available_bytes: 0,
            });
        }
    }

    let mut out = Vec::new();
    if let Some(devs) = json.get("blockdevices").and_then(|v| v.as_array()) {
        for dev in devs {
            collect(dev, mounted_devices, &mut out);
        }
    }
    out
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn parse_diskutil_plist_unmounted(xml: &str, mounted_devices: &HashSet<String>) -> Vec<VolumeInfo> {
    fn extract_tag<'a>(line: &'a str, tag: &str) -> Option<&'a str> {
        let open = format!("<{tag}>");
        let close = format!("</{tag}>");
        let start = line.find(&open)? + open.len();
        let end = line[start..].find(&close)? + start;
        Some(&line[start..end])
    }

    #[derive(Default)]
    struct DictFrame {
        device_id: Option<String>,
        volume_name: Option<String>,
        content: Option<String>,
        mount_point: Option<String>,
        size: u64,
        has_nested_volumes: bool,
        last_key: Option<String>,
    }

    let mut stack: Vec<DictFrame> = Vec::new();
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for raw_line in xml.lines() {
        let line = raw_line.trim();
        if line == "<dict>" {
            if let Some(parent) = stack.last_mut()
                && matches!(
                    parent.last_key.as_deref(),
                    Some("Partitions" | "APFSVolumes" | "APFSSnapshots")
                )
            {
                parent.has_nested_volumes = true;
            }
            stack.push(DictFrame::default());
            continue;
        }
        if line == "</dict>" {
            if let Some(frame) = stack.pop()
                && !frame.has_nested_volumes
                && frame.mount_point.is_none()
                && let Some(dev_id) = frame.device_id
            {
                let dev_path = format!("/dev/{dev_id}");
                if mounted_devices.contains(&dev_path) || !seen.insert(dev_path.clone()) {
                    continue;
                }
                let content = frame.content.as_deref().unwrap_or("");
                let vol_name = frame
                    .volume_name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty());

                let hidden_content = matches!(
                    content,
                    "" | "EFI"
                        | "Apple_Boot"
                        | "Apple_APFS_ISC"
                        | "Apple_APFS_Recovery"
                        | "Apple_KernelCoreDump"
                        | "GUID_partition_scheme"
                        | "FDisk_partition_scheme"
                        | "Apple_partition_map"
                        | "Microsoft Reserved"
                        | "Windows Recovery Environment"
                );
                let hidden_vol_name = matches!(
                    vol_name,
                    Some(
                        "Preboot"
                            | "Recovery"
                            | "VM"
                            | "Update"
                            | "xART"
                            | "iSCPreboot"
                            | "Hardware"
                            | "EFI"
                    )
                );
                let is_user_fs = matches!(
                    content,
                    "Apple_APFS"
                        | "Apple_HFS"
                        | "Microsoft Basic Data"
                        | "Windows_NTFS"
                        | "DOS_FAT_32"
                        | "DOS_FAT_16"
                        | "ExFAT"
                        | "Linux Filesystem"
                );

                // Skip raw APFS containers (no VolumeName) and system partitions.
                let valid = if content == "Apple_APFS" {
                    vol_name.is_some() && !hidden_vol_name
                } else {
                    !hidden_content && !hidden_vol_name && (vol_name.is_some() || is_user_fs)
                };

                if valid {
                    let display = vol_name.map(ToOwned::to_owned).unwrap_or_else(|| {
                        if frame.size > 0 {
                            format!("{} ({})", format_size(frame.size), dev_id)
                        } else {
                            dev_id.clone()
                        }
                    });
                    out.push(VolumeInfo {
                        name: display,
                        mount_point: None,
                        device: Some(dev_path),
                        total_bytes: frame.size,
                        available_bytes: 0,
                    });
                }
            }
            continue;
        }

        let Some(frame) = stack.last_mut() else {
            continue;
        };
        if let Some(key) = extract_tag(line, "key") {
            frame.last_key = Some(key.to_string());
        } else if let Some(val) = extract_tag(line, "string") {
            match frame.last_key.as_deref() {
                Some("DeviceIdentifier") => frame.device_id = Some(val.to_string()),
                Some("VolumeName") => frame.volume_name = Some(val.to_string()),
                Some("Content") => frame.content = Some(val.to_string()),
                Some("MountPoint") if !val.is_empty() => frame.mount_point = Some(val.to_string()),
                _ => {}
            }
        } else if let Some(val) = extract_tag(line, "integer")
            && frame.last_key.as_deref() == Some("Size")
            && let Ok(n) = val.parse::<u64>()
        {
            frame.size = n;
        }
    }

    out
}

#[cfg(target_os = "macos")]
fn macos_unmounted_volumes(mounted_devices: &HashSet<String>) -> Vec<VolumeInfo> {
    let Ok(out) = std::process::Command::new("diskutil")
        .args(["list", "-plist"])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let xml = String::from_utf8_lossy(&out.stdout);
    parse_diskutil_plist_unmounted(&xml, mounted_devices)
}

pub fn list_volumes() -> Vec<VolumeInfo> {
    let disks = Disks::new_with_refreshed_list();
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut mounted_devices = HashSet::new();

    #[cfg(target_os = "linux")]
    mounted_devices.extend(linux_mounted_devices());

    for disk in disks.list() {
        let raw_dev = disk.name().to_string_lossy().trim().to_string();
        if raw_dev.starts_with("/dev/") {
            mounted_devices.insert(raw_dev.clone());
        }

        let mp = disk.mount_point().to_path_buf();
        if !seen.insert(mp.clone()) {
            continue;
        }

        let s = mp.to_string_lossy();
        #[cfg(target_os = "macos")]
        let skip_mount =
            s.starts_with("/System/Volumes") || s.starts_with("/private") || s.starts_with("/dev");
        #[cfg(target_os = "linux")]
        let skip_mount = s.starts_with("/proc")
            || s.starts_with("/sys")
            || s.starts_with("/dev")
            || s.starts_with("/snap")
            || s.starts_with("/boot")
            || s.starts_with("/efi")
            || s.starts_with("/tmp")
            || s.starts_with("/var/lib/docker")
            || s.starts_with("/var/lib/containers")
            || s.starts_with("/var/snap")
            || (s.starts_with("/run") && !s.starts_with("/run/media"));
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        let skip_mount = false;
        if skip_mount {
            continue;
        }

        let total = disk.total_space();
        if total == 0 {
            continue;
        }
        let name = if mp == Path::new("/") {
            if raw_dev.is_empty() || raw_dev.starts_with("/dev/") {
                tr("Computer").to_string()
            } else {
                raw_dev.clone()
            }
        } else if !raw_dev.is_empty() && !raw_dev.starts_with("/dev/") {
            raw_dev.clone()
        } else {
            mp.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Volume")
                .to_string()
        };

        out.push(VolumeInfo {
            name,
            mount_point: Some(mp),
            device: raw_dev.starts_with("/dev/").then_some(raw_dev),
            total_bytes: total,
            available_bytes: disk.available_space(),
        });
    }

    #[cfg(target_os = "linux")]
    out.extend(linux_unmounted_volumes(&mounted_devices));

    #[cfg(target_os = "macos")]
    out.extend(macos_unmounted_volumes(&mounted_devices));

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_query_is_accent_insensitive_and_multi_term() {
        let root = std::env::temp_dir().join(format!("files-filter-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let starred = HashSet::new();
        let entries: Vec<FileEntry> = ["2024_Ação_Final.txt", "outro.txt"]
            .iter()
            .map(|n| {
                let p = root.join(n);
                fs::write(&p, b"x").unwrap();
                FileEntry::from_path(&p, &starred).unwrap()
            })
            .collect();
        let out = sort_and_filter_entries(
            &entries,
            true,
            Some("acao 2024"),
            SortBy::Name,
            false,
            false,
        );
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].name, "2024_Ação_Final.txt");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn natural_sorting_orders_numbers_humanly() {
        assert_eq!(natural_cmp("file2.txt", "file10.txt"), Ordering::Less);
        assert_eq!(natural_cmp("Alpha", "beta"), Ordering::Less);
    }

    #[test]
    fn format_size_formats_units() {
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1500), "1.5 KB");
        assert_eq!(format_size(2_500_000), "2.5 MB");
    }

    #[test]
    fn plist_tag_detection_handles_empty_and_non_empty_arrays() {
        // Empty binary plist array [] generated by plistlib.dumps([], fmt=FMT_BINARY)
        let empty_bplist: &[u8] = &[
            0x62, 0x70, 0x6c, 0x69, 0x73, 0x74, 0x30, 0x30, 0xa0, 0x08, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x09,
        ];
        assert!(!plist_bytes_have_tags(empty_bplist));

        // Non-empty binary plist ["Red\n6"]
        let tagged_bplist: &[u8] = &[
            0x62, 0x70, 0x6c, 0x69, 0x73, 0x74, 0x30, 0x30, 0xa1, 0x01, 0x55, 0x52, 0x65, 0x64,
            0x0a, 0x36, 0x08, 0x0a, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x01, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10,
        ];
        assert!(plist_bytes_have_tags(tagged_bplist));

        assert!(plist_bytes_have_tags(
            b"<?xml version=\"1.0\"?><plist><array><string>Blue</string></array></plist>"
        ));
        assert!(!plist_bytes_have_tags(
            b"<?xml version=\"1.0\"?><plist><array/></plist>"
        ));
        assert!(!plist_bytes_have_tags(b"bplist00"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_folder_tag_xattr_marks_folder_as_starred() {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;

        let dir = std::env::temp_dir().join(format!("files_gpui_tag_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        assert!(!has_macos_folder_tag(&dir));
        let entry_untagged = FileEntry::from_path(&dir, &HashSet::new()).unwrap();
        assert!(!entry_untagged.is_starred);
        assert!(!entry_untagged.is_macos_tagged);

        let tagged_bplist: &[u8] = &[
            0x62, 0x70, 0x6c, 0x69, 0x73, 0x74, 0x30, 0x30, 0xa1, 0x01, 0x55, 0x52, 0x65, 0x64,
            0x0a, 0x36, 0x08, 0x0a, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x01, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10,
        ];
        let c_path = CString::new(dir.as_os_str().as_bytes()).unwrap();
        let rc = unsafe {
            libc::setxattr(
                c_path.as_ptr(),
                c"com.apple.metadata:_kMDItemUserTags".as_ptr(),
                tagged_bplist.as_ptr().cast(),
                tagged_bplist.len(),
                0,
                0,
            )
        };
        assert_eq!(rc, 0);

        assert!(has_macos_folder_tag(&dir));
        let entry_tagged = FileEntry::from_path(&dir, &HashSet::new()).unwrap();
        assert!(entry_tagged.is_starred);
        assert!(entry_tagged.is_macos_tagged);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn macos_finder_icon_file_is_treated_as_hidden() {
        assert!(is_entry_hidden(Path::new("/tmp/foo/Icon\r"), "Icon\r"));
        assert!(is_entry_hidden(Path::new("/tmp/.git"), ".git"));
        assert!(!is_entry_hidden(Path::new("/tmp/Icon.png"), "Icon.png"));
    }

    #[test]
    fn parse_gio_mount_list_extracts_unmounted_volumes_only() {
        let sample = r#"
Drive(0): TOSHIBA MQ04ABF100
  Type: GProxyDrive (GProxyVolumeMonitorUDisks2)
  ids:
   unix-device: '/dev/sda'
  Volume(0): Volume de 981 GB
    Type: GProxyVolume (GProxyVolumeMonitorUDisks2)
    ids:
     class: 'device'
     unix-device: '/dev/sda3'
    can_mount=1
  Volume(1): Backup USB
    Type: GProxyVolume (GProxyVolumeMonitorUDisks2)
    ids:
     unix-device: '/dev/sdc1'
    can_mount=1
    Mount(0): Backup USB -> file:///media/user/Backup%20USB
      Type: GProxyMount
"#;
        let mounted = HashSet::new();
        let vols = parse_gio_mount_list(sample, &mounted);
        assert_eq!(vols.len(), 1);
        assert_eq!(vols[0].name, "Volume de 981 GB");
        assert_eq!(vols[0].device.as_deref(), Some("/dev/sda3"));
        assert!(vols[0].mount_point.is_none());

        let mut already_mounted = HashSet::new();
        already_mounted.insert("/dev/sda3".to_string());
        assert!(parse_gio_mount_list(sample, &already_mounted).is_empty());
    }

    #[test]
    fn parse_diskutil_plist_extracts_unmounted_user_volumes_only() {
        let sample = r#"
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0">
<dict>
  <key>AllDisksAndPartitions</key>
  <array>
    <dict>
      <key>DeviceIdentifier</key>
      <string>disk4</string>
      <key>Content</key>
      <string>GUID_partition_scheme</string>
      <key>Partitions</key>
      <array>
        <dict>
          <key>Content</key>
          <string>EFI</string>
          <key>DeviceIdentifier</key>
          <string>disk4s1</string>
          <key>Size</key>
          <integer>209715200</integer>
        </dict>
        <dict>
          <key>Content</key>
          <string>Microsoft Basic Data</string>
          <key>DeviceIdentifier</key>
          <string>disk4s2</string>
          <key>Size</key>
          <integer>1000000000000</integer>
          <key>VolumeName</key>
          <string>ExternalHDD</string>
        </dict>
        <dict>
          <key>Content</key>
          <string>Apple_APFS</string>
          <key>DeviceIdentifier</key>
          <string>disk4s3</string>
          <key>MountPoint</key>
          <string>/Volumes/MountedDisk</string>
          <key>VolumeName</key>
          <string>MountedDisk</string>
        </dict>
      </array>
    </dict>
    <dict>
      <key>DeviceIdentifier</key>
      <string>disk3</string>
      <key>APFSVolumes</key>
      <array>
        <dict>
          <key>Content</key>
          <string>Apple_APFS</string>
          <key>DeviceIdentifier</key>
          <string>disk3s2</string>
          <key>VolumeName</key>
          <string>Preboot</string>
        </dict>
        <dict>
          <key>Content</key>
          <string>Apple_APFS</string>
          <key>DeviceIdentifier</key>
          <string>disk3s5</string>
          <key>Size</key>
          <integer>500000000000</integer>
          <key>VolumeName</key>
          <string>Archive</string>
        </dict>
      </array>
    </dict>
  </array>
</dict>
</plist>
"#;
        let vols = parse_diskutil_plist_unmounted(sample, &HashSet::new());
        assert_eq!(vols.len(), 2);
        assert_eq!(vols[0].name, "ExternalHDD");
        assert_eq!(vols[0].device.as_deref(), Some("/dev/disk4s2"));
        assert_eq!(vols[0].total_bytes, 1_000_000_000_000);
        assert_eq!(vols[1].name, "Archive");
        assert_eq!(vols[1].device.as_deref(), Some("/dev/disk3s5"));
    }
}
