use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use directories::{ProjectDirs, UserDirs};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ColorScheme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ViewKind {
    #[default]
    Grid,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SortBy {
    #[default]
    Name,
    Size,
    Type,
    Modified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ClickPolicy {
    #[default]
    Double,
    Single,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DateFormat {
    #[default]
    Simple,
    Detailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ListColumn {
    Size,
    Type,
    Owner,
    Group,
    Permissions,
    Modified,
    Accessed,
    Created,
    DetailedType,
}

impl ListColumn {
    pub const ALL: [Self; 9] = [
        Self::Size,
        Self::Type,
        Self::Owner,
        Self::Group,
        Self::Permissions,
        Self::Modified,
        Self::Accessed,
        Self::Created,
        Self::DetailedType,
    ];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Size => "Size",
            Self::Type => "Type",
            Self::Owner => "Owner",
            Self::Group => "Group",
            Self::Permissions => "Permissions",
            Self::Modified => "Modified",
            Self::Accessed => "Accessed",
            Self::Created => "Created",
            Self::DetailedType => "Detailed Type",
        }
    }

    pub fn default_visible(self) -> bool {
        matches!(self, Self::Size | Self::Type | Self::Modified)
    }

    pub fn width_px(self) -> f32 {
        match self {
            Self::Size => 86.0,
            Self::Type => 125.0,
            Self::Owner => 105.0,
            Self::Group => 105.0,
            Self::Permissions => 105.0,
            Self::Modified => 140.0,
            Self::Accessed => 140.0,
            Self::Created => 140.0,
            Self::DetailedType => 165.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ListColumnConfig {
    pub column: ListColumn,
    pub visible: bool,
    #[serde(default)]
    pub width: Option<f32>,
}

impl ListColumnConfig {
    pub fn effective_width(&self) -> f32 {
        self.width
            .unwrap_or_else(|| self.column.width_px())
            .clamp(56.0, 500.0)
    }
}

pub fn default_list_columns() -> Vec<ListColumnConfig> {
    ListColumn::ALL
        .into_iter()
        .map(|column| ListColumnConfig {
            column,
            visible: column.default_visible(),
            width: None,
        })
        .collect()
}

pub fn normalize_list_columns(cols: &mut Vec<ListColumnConfig>) {
    let mut seen = HashSet::new();
    cols.retain(|c| seen.insert(c.column));
    for column in ListColumn::ALL {
        if !seen.contains(&column) {
            cols.push(ListColumnConfig {
                column,
                visible: column.default_visible(),
                width: None,
            });
        }
    }
}

pub const DEFAULT_SIDEBAR_WIDTH: f32 = 216.0;
pub const MIN_SIDEBAR_WIDTH: f32 = 140.0;
pub const MAX_SIDEBAR_WIDTH: f32 = 380.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QuickAccessItem {
    Recent,
    Starred,
    Home,
    Applications,
    Desktop,
    Documents,
    Downloads,
    Pictures,
    Music,
    Videos,
    Trash,
}

impl QuickAccessItem {
    pub const ALL: [Self; 11] = [
        Self::Recent,
        Self::Starred,
        Self::Home,
        Self::Applications,
        Self::Desktop,
        Self::Documents,
        Self::Downloads,
        Self::Pictures,
        Self::Music,
        Self::Videos,
        Self::Trash,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Recent => crate::i18n::tr("Recent"),
            Self::Starred => crate::i18n::tr("Starred"),
            Self::Home => crate::i18n::tr("Home"),
            Self::Applications => crate::i18n::tr("Applications"),
            Self::Desktop => crate::i18n::tr("Desktop"),
            Self::Documents => crate::i18n::tr("Documents"),
            Self::Downloads => crate::i18n::tr("Downloads"),
            Self::Pictures => crate::i18n::tr("Pictures"),
            Self::Music => crate::i18n::tr("Music"),
            Self::Videos => crate::i18n::tr("Videos"),
            Self::Trash => crate::i18n::tr("Trash"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuickAccessSettings {
    pub recent: bool,
    pub starred: bool,
    pub home: bool,
    pub applications: bool,
    pub desktop: bool,
    pub documents: bool,
    pub downloads: bool,
    pub pictures: bool,
    pub music: bool,
    pub videos: bool,
    pub trash: bool,
}

impl Default for QuickAccessSettings {
    fn default() -> Self {
        Self {
            recent: true,
            starred: true,
            home: true,
            applications: true,
            desktop: true,
            documents: true,
            downloads: true,
            pictures: true,
            music: true,
            videos: true,
            trash: true,
        }
    }
}

impl QuickAccessSettings {
    pub fn is_visible(&self, item: QuickAccessItem) -> bool {
        match item {
            QuickAccessItem::Recent => self.recent,
            QuickAccessItem::Starred => self.starred,
            QuickAccessItem::Home => self.home,
            QuickAccessItem::Applications => self.applications,
            QuickAccessItem::Desktop => self.desktop,
            QuickAccessItem::Documents => self.documents,
            QuickAccessItem::Downloads => self.downloads,
            QuickAccessItem::Pictures => self.pictures,
            QuickAccessItem::Music => self.music,
            QuickAccessItem::Videos => self.videos,
            QuickAccessItem::Trash => self.trash,
        }
    }

    pub fn set_visible(&mut self, item: QuickAccessItem, visible: bool) {
        match item {
            QuickAccessItem::Recent => self.recent = visible,
            QuickAccessItem::Starred => self.starred = visible,
            QuickAccessItem::Home => self.home = visible,
            QuickAccessItem::Applications => self.applications = visible,
            QuickAccessItem::Desktop => self.desktop = visible,
            QuickAccessItem::Documents => self.documents = visible,
            QuickAccessItem::Downloads => self.downloads = visible,
            QuickAccessItem::Pictures => self.pictures = visible,
            QuickAccessItem::Music => self.music = visible,
            QuickAccessItem::Videos => self.videos = visible,
            QuickAccessItem::Trash => self.trash = visible,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub color_scheme: ColorScheme,
    pub default_view: ViewKind,
    pub grid_zoom_level: u8, // 0..=4 (36, 48, 64, 88, 112 px)
    pub list_zoom_level: u8, // 0..=2 (18, 22, 28 px)
    pub sort_by: SortBy,
    pub sort_descending: bool,
    pub folders_first: bool,
    pub show_hidden: bool,
    pub click_policy: ClickPolicy,
    pub date_format: DateFormat,
    pub confirm_delete_permanently: bool,
    pub show_delete_permanently: bool,
    pub always_use_location_entry: bool,
    pub recursive_search: bool,
    pub show_image_thumbnails: bool,
    pub use_system_icons: bool,
    pub sidebar_visible: bool,
    pub sidebar_width: f32,
    pub quick_access: QuickAccessSettings,
    pub window_width: f32,
    pub window_height: f32,
    pub list_columns: Vec<ListColumnConfig>,
    pub folder_list_columns: HashMap<PathBuf, Vec<ListColumnConfig>>,
    pub name_column_width: Option<f32>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            color_scheme: ColorScheme::System,
            default_view: ViewKind::Grid,
            grid_zoom_level: 2,
            list_zoom_level: 1,
            sort_by: SortBy::Name,
            sort_descending: false,
            folders_first: true,
            show_hidden: false,
            click_policy: ClickPolicy::Double,
            date_format: DateFormat::Simple,
            confirm_delete_permanently: true,
            show_delete_permanently: true,
            always_use_location_entry: false,
            recursive_search: true,
            show_image_thumbnails: true,
            use_system_icons: false,
            sidebar_visible: true,
            sidebar_width: DEFAULT_SIDEBAR_WIDTH,
            quick_access: QuickAccessSettings::default(),
            window_width: 980.0,
            window_height: 620.0,
            list_columns: default_list_columns(),
            folder_list_columns: HashMap::new(),
            name_column_width: None,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let path = config_dir().join("settings.json");
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let mut settings: Self = serde_json::from_str(&raw).unwrap_or_default();
        settings.sidebar_width = settings
            .sidebar_width
            .clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH);
        normalize_list_columns(&mut settings.list_columns);
        for cols in settings.folder_list_columns.values_mut() {
            normalize_list_columns(cols);
        }
        settings
    }

    pub fn columns_for_dir(&self, dir: Option<&Path>) -> &[ListColumnConfig] {
        if let Some(d) = dir
            && let Some(custom) = self.folder_list_columns.get(d)
        {
            return custom;
        }
        &self.list_columns
    }

    pub fn save(&self) {
        let dir = config_dir();
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(dir.join("settings.json"), json);
        }
    }

    pub fn grid_icon_px(&self) -> f32 {
        match self.grid_zoom_level {
            0 => 40.0,
            1 => 52.0,
            2 => 64.0,
            3 => 84.0,
            _ => 108.0,
        }
    }

    pub fn grid_cell_width(&self) -> f32 {
        match self.grid_zoom_level {
            0 => 100.0,
            1 => 116.0,
            2 => 134.0,
            3 => 154.0,
            _ => 176.0,
        }
    }

    pub fn list_row_height(&self) -> f32 {
        match self.list_zoom_level {
            0 => 30.0,
            1 => 36.0,
            _ => 44.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Bookmark {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", content = "value")]
pub enum CustomFolderIcon {
    Adwaita(String),
    Image(PathBuf),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UserDataStore {
    pub bookmarks: Vec<Bookmark>,
    pub starred: HashSet<PathBuf>,
    pub recent: Vec<PathBuf>,
    pub custom_folder_icons: HashMap<PathBuf, CustomFolderIcon>,
    pub custom_folder_colors: HashMap<PathBuf, String>,
}

impl UserDataStore {
    pub fn load() -> Self {
        let path = config_dir().join("user_data.json");
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) {
        let dir = config_dir();
        if fs::create_dir_all(&dir).is_err() {
            return;
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(dir.join("user_data.json"), json);
        }
    }

    pub fn toggle_star(&mut self, path: &PathBuf) -> bool {
        let added = if self.starred.contains(path) {
            self.starred.remove(path);
            false
        } else {
            self.starred.insert(path.clone());
            true
        };
        self.save();
        added
    }

    pub fn add_bookmark(&mut self, path: PathBuf) -> bool {
        if self.bookmarks.iter().any(|b| b.path == path) {
            return false;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        self.bookmarks.push(Bookmark { name, path });
        self.save();
        true
    }

    pub fn remove_bookmark(&mut self, path: &PathBuf) {
        self.bookmarks.retain(|b| &b.path != path);
        self.save();
    }

    pub fn rename_bookmark(&mut self, path: &PathBuf, new_name: &str) {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(bm) = self.bookmarks.iter_mut().find(|b| &b.path == path) {
            bm.name = trimmed.to_string();
            self.save();
        }
    }

    pub fn record_recent(&mut self, path: PathBuf) {
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(100);
        self.save();
    }

    pub fn set_custom_folder_icon(&mut self, dir: PathBuf, icon: CustomFolderIcon) {
        self.custom_folder_icons.insert(dir, icon);
        self.save();
    }

    pub fn clear_custom_folder_icon(&mut self, dir: &Path) {
        let removed_icon = self.custom_folder_icons.remove(dir).is_some();
        let removed_color = self.custom_folder_colors.remove(dir).is_some();
        if removed_icon || removed_color {
            self.save();
        }
    }

    pub fn set_custom_folder_color(&mut self, dir: PathBuf, hex: String) {
        if matches!(
            self.custom_folder_icons.get(&dir),
            Some(CustomFolderIcon::Image(_))
        ) {
            self.custom_folder_icons.remove(&dir);
        }
        self.custom_folder_colors.insert(dir, hex);
        self.save();
    }

    pub fn clear_custom_folder_color(&mut self, dir: &Path) {
        if self.custom_folder_colors.remove(dir).is_some() {
            self.save();
        }
    }
}

pub fn config_dir() -> PathBuf {
    static CONFIG_DIR: OnceLock<PathBuf> = OnceLock::new();
    CONFIG_DIR
        .get_or_init(|| {
            if let Some(proj) = ProjectDirs::from("org", "gnome", "files-gpui") {
                proj.config_dir().to_path_buf()
            } else {
                home_dir_ref().join(".config").join("files-gpui")
            }
        })
        .clone()
}

pub fn cache_dir() -> PathBuf {
    static CACHE_DIR: OnceLock<PathBuf> = OnceLock::new();
    CACHE_DIR
        .get_or_init(|| {
            if let Some(proj) = ProjectDirs::from("org", "gnome", "files-gpui") {
                proj.cache_dir().to_path_buf()
            } else {
                home_dir_ref().join(".cache").join("files-gpui")
            }
        })
        .clone()
}

struct CachedUserDirPaths {
    home: PathBuf,
    desktop: Option<PathBuf>,
    documents: Option<PathBuf>,
    downloads: Option<PathBuf>,
    music: Option<PathBuf>,
    pictures: Option<PathBuf>,
    videos: Option<PathBuf>,
    public: Option<PathBuf>,
    templates: Option<PathBuf>,
}

fn cached_user_dirs() -> &'static CachedUserDirPaths {
    static USER_DIRS: OnceLock<CachedUserDirPaths> = OnceLock::new();
    USER_DIRS.get_or_init(|| {
        let ud = UserDirs::new();
        let home = ud
            .as_ref()
            .map(|u| u.home_dir().to_path_buf())
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("/"));
        let candidate = |p: Option<&Path>, fallback: &str| -> Option<PathBuf> {
            Some(p.map(PathBuf::from).unwrap_or_else(|| home.join(fallback)))
        };
        CachedUserDirPaths {
            desktop: candidate(ud.as_ref().and_then(|u| u.desktop_dir()), "Desktop"),
            documents: candidate(ud.as_ref().and_then(|u| u.document_dir()), "Documents"),
            downloads: candidate(ud.as_ref().and_then(|u| u.download_dir()), "Downloads"),
            music: candidate(ud.as_ref().and_then(|u| u.audio_dir()), "Music"),
            pictures: candidate(ud.as_ref().and_then(|u| u.picture_dir()), "Pictures"),
            videos: candidate(ud.as_ref().and_then(|u| u.video_dir()), "Videos"),
            public: candidate(ud.as_ref().and_then(|u| u.public_dir()), "Public"),
            templates: candidate(ud.as_ref().and_then(|u| u.template_dir()), "Templates"),
            home,
        }
    })
}

pub fn home_dir_ref() -> &'static Path {
    &cached_user_dirs().home
}

pub fn home_dir() -> PathBuf {
    cached_user_dirs().home.clone()
}

pub struct StandardDirs {
    pub home: PathBuf,
    pub desktop: Option<PathBuf>,
    pub documents: Option<PathBuf>,
    pub downloads: Option<PathBuf>,
    pub music: Option<PathBuf>,
    pub pictures: Option<PathBuf>,
    pub videos: Option<PathBuf>,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub public: Option<PathBuf>,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub templates: Option<PathBuf>,
}

pub fn standard_dirs() -> StandardDirs {
    let cached = cached_user_dirs();
    let check = |p: &Option<PathBuf>, fallback: &str| -> Option<PathBuf> {
        p.as_ref().filter(|d| d.exists()).cloned().or_else(|| {
            let fb = cached.home.join(fallback);
            fb.exists().then_some(fb)
        })
    };
    StandardDirs {
        desktop: check(&cached.desktop, "Desktop"),
        documents: check(&cached.documents, "Documents"),
        downloads: check(&cached.downloads, "Downloads"),
        music: check(&cached.music, "Music"),
        pictures: check(&cached.pictures, "Pictures"),
        videos: check(&cached.videos, "Videos"),
        public: check(&cached.public, "Public"),
        templates: check(&cached.templates, "Templates"),
        home: cached.home.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_access_defaults_all_visible_and_roundtrips() {
        let mut settings: Settings =
            serde_json::from_str("{}").expect("deserialize empty settings");
        assert!(!settings.use_system_icons);
        for item in QuickAccessItem::ALL {
            assert!(settings.quick_access.is_visible(item));
        }

        settings.use_system_icons = true;
        settings
            .quick_access
            .set_visible(QuickAccessItem::Applications, false);
        settings
            .quick_access
            .set_visible(QuickAccessItem::Videos, false);
        assert!(
            !settings
                .quick_access
                .is_visible(QuickAccessItem::Applications)
        );
        assert!(!settings.quick_access.is_visible(QuickAccessItem::Videos));

        let json = serde_json::to_string(&settings).expect("serialize settings");
        let parsed: Settings = serde_json::from_str(&json).expect("deserialize settings");
        assert_eq!(parsed.quick_access, settings.quick_access);
        assert!(parsed.use_system_icons);
    }

    #[test]
    fn custom_folder_icons_default_empty_and_roundtrip() {
        let mut store: UserDataStore = serde_json::from_str("{}").expect("deserialize empty store");
        assert!(store.custom_folder_icons.is_empty());

        let dir1 = PathBuf::from("/tmp/folder_one");
        let dir2 = PathBuf::from("/tmp/folder_two");
        store.custom_folder_icons.insert(
            dir1.clone(),
            CustomFolderIcon::Adwaita("adwaita/places/folder-rust.svg".to_string()),
        );
        store.custom_folder_icons.insert(
            dir2.clone(),
            CustomFolderIcon::Image(PathBuf::from("/tmp/icon.png")),
        );
        store.set_custom_folder_color(dir1.clone(), "2ec27e".to_string());

        let json = serde_json::to_string(&store).expect("serialize store");
        let parsed: UserDataStore = serde_json::from_str(&json).expect("deserialize store");
        assert_eq!(
            parsed.custom_folder_icons.get(&dir1),
            Some(&CustomFolderIcon::Adwaita(
                "adwaita/places/folder-rust.svg".to_string()
            ))
        );
        assert_eq!(
            parsed.custom_folder_icons.get(&dir2),
            Some(&CustomFolderIcon::Image(PathBuf::from("/tmp/icon.png")))
        );
        assert_eq!(
            parsed.custom_folder_colors.get(&dir1).map(String::as_str),
            Some("2ec27e")
        );
    }
}
