use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

use crate::fs_model::FileEntry;
use crate::thumbnails::{
    VideoThumbKey, cached_video_thumbnail_path, existing_cached_thumbnail, thumbs_cache_dir,
};

#[derive(Debug, Clone)]
pub enum SystemIconSource {
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    LinuxSvg(PathBuf),
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    MacOs(PathBuf),
}

pub fn generate_system_icon(key: &VideoThumbKey, source: &SystemIconSource) -> Option<PathBuf> {
    if let Some(existing) = existing_cached_thumbnail(key) {
        return Some(existing);
    }

    let cache_root = thumbs_cache_dir();
    fs::create_dir_all(&cache_root).ok()?;
    let final_path = cached_video_thumbnail_path(key);
    let tmp_path = cache_root.join(format!(
        ".sysicon-{}-{}.png",
        std::process::id(),
        final_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("icon")
    ));

    let produced = match source {
        SystemIconSource::LinuxSvg(svg_path) => {
            crate::thumbnails::render_svg_to_png(svg_path, &tmp_path)
        }
        SystemIconSource::MacOs(file_path) => generate_macos_icon_png(file_path, &tmp_path),
    };

    let result = if let Some(src) = produced
        && fs::metadata(&src).is_ok_and(|m| m.is_file() && m.len() > 0)
    {
        if fs::rename(&src, &final_path).is_ok() {
            Some(final_path)
        } else if fs::copy(&src, &final_path).is_ok() {
            let _ = fs::remove_file(&src);
            Some(final_path)
        } else {
            None
        }
    } else {
        None
    };

    let _ = fs::remove_file(&tmp_path);
    result
}

#[cfg(target_os = "macos")]
fn generate_macos_icon_png(file_path: &Path, out_png: &Path) -> Option<PathBuf> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::NSString;

    let ws = NSWorkspace::sharedWorkspace();
    let ns_path = NSString::from_str(&file_path.to_string_lossy());
    let icon = ws.iconForFile(&ns_path);
    crate::thumbnails::save_ns_image_as_png(&icon, out_png)
}

#[cfg(not(target_os = "macos"))]
fn generate_macos_icon_png(_file_path: &Path, _out_png: &Path) -> Option<PathBuf> {
    None
}

#[cfg(target_os = "macos")]
fn is_macos_bundle_dir(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "app"
                    | "xcodeproj"
                    | "xcworkspace"
                    | "playground"
                    | "framework"
                    | "bundle"
                    | "prefpane"
                    | "pkg"
                    | "mpkg"
                    | "plugin"
                    | "saver"
                    | "kext"
                    | "qlgenerator"
                    | "mdimporter"
                    | "appex"
                    | "rtfd"
                    | "photoslibrary"
                    | "musiclibrary"
            )
        })
}

#[cfg(target_os = "macos")]
fn is_macos_special_dir(entry: &FileEntry) -> bool {
    if entry.is_symlink || is_macos_bundle_dir(&entry.path) {
        return true;
    }
    let home = crate::config::home_dir_ref();
    if entry.path == home {
        return true;
    }
    if entry.path.parent() == Some(home)
        && matches!(
            entry.name.as_str(),
            "Desktop"
                | "Documents"
                | "Downloads"
                | "Music"
                | "Pictures"
                | "Movies"
                | "Public"
                | "Applications"
                | "Library"
        )
    {
        return true;
    }
    matches!(
        entry.path.to_str(),
        Some("/" | "/Applications" | "/Users" | "/System" | "/Library" | "/Volumes" | "/Network")
    )
}

#[cfg(target_os = "macos")]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path)
        .map(|m| m.is_file() && (m.permissions().mode() & 0o111) != 0)
        .unwrap_or(false)
}

#[cfg(target_os = "macos")]
pub fn system_icon_task(entry: &FileEntry) -> Option<(VideoThumbKey, SystemIconSource)> {
    if let Some(k) = crate::thumbnails::app_icon_key(entry) {
        return Some((k, SystemIconSource::MacOs(entry.path.clone())));
    }
    if let Some(k) = crate::thumbnails::finder_folder_icon_key(entry) {
        return Some((k, SystemIconSource::MacOs(entry.path.clone())));
    }
    let key = if entry.is_dir {
        if is_macos_special_dir(entry) {
            (entry.path.clone(), 0x5359_4431, 0)
        } else {
            (PathBuf::from("__macos_system_folder__"), 0x5359_4430, 0)
        }
    } else if let Some(ext) = entry
        .path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .filter(|e| !e.is_empty())
    {
        (
            PathBuf::from(format!("__macos_ext__.{ext}")),
            0x5359_4631,
            0,
        )
    } else {
        let tag = if is_executable_file(&entry.path) {
            "__macos_exec__"
        } else {
            "__macos_plain__"
        };
        (PathBuf::from(tag), 0x5359_4632, 0)
    };
    Some((key, SystemIconSource::MacOs(entry.path.clone())))
}

#[cfg(target_os = "macos")]
pub fn resolve_linux_raster_icon(_entry: &FileEntry) -> Option<PathBuf> {
    None
}

#[cfg(target_os = "macos")]
pub fn resolve_linux_generic_icon(_is_dir: bool) -> Option<PathBuf> {
    None
}

#[cfg(target_os = "macos")]
pub fn invalidate_linux_icon_theme_cache() {}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;
    use std::sync::{Arc, LazyLock, OnceLock};
    use std::time::UNIX_EPOCH;

    use parking_lot::RwLock;

    use crate::config::{home_dir_ref, standard_dirs};
    use crate::fs_model::FileCategory;

    static ACTIVE_THEME_NAME: RwLock<Option<String>> = RwLock::new(None);
    static THEME_CACHE: LazyLock<RwLock<HashMap<String, Option<Arc<ThemeIndex>>>>> =
        LazyLock::new(|| RwLock::new(HashMap::new()));
    static THEME_CHAIN_CACHE: RwLock<Option<(String, Vec<Arc<ThemeIndex>>)>> = RwLock::new(None);

    pub fn invalidate_icon_theme_cache() {
        *ACTIVE_THEME_NAME.write() = None;
        *THEME_CHAIN_CACHE.write() = None;
        THEME_CACHE.write().clear();
    }

    fn parse_ini_value(line: &str, key: &str) -> Option<String> {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.starts_with(';') {
            return None;
        }
        let (k, v) = trimmed.split_once('=')?;
        if k.trim() != key {
            return None;
        }
        let val = v.trim().trim_matches('"').trim_matches('\'').trim();
        if val.is_empty() {
            None
        } else {
            Some(val.to_string())
        }
    }

    fn read_gtk_ini_theme(path: &Path) -> Option<String> {
        let content = fs::read_to_string(path).ok()?;
        for line in content.lines() {
            if let Some(val) = parse_ini_value(line, "gtk-icon-theme-name") {
                return Some(val);
            }
        }
        None
    }

    fn read_kdeglobals_theme(path: &Path) -> Option<String> {
        let content = fs::read_to_string(path).ok()?;
        let mut in_icons = false;
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                in_icons = trimmed == "[Icons]";
                continue;
            }
            if in_icons && let Some(val) = parse_ini_value(trimmed, "Theme") {
                return Some(val);
            }
        }
        None
    }

    fn xdg_config_home() -> PathBuf {
        std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir_ref().join(".config"))
    }

    fn query_linux_icon_theme() -> String {
        if let Ok(out) = Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "icon-theme"])
            .output()
            && out.status.success()
        {
            let raw = String::from_utf8_lossy(&out.stdout);
            let name = raw.trim().trim_matches('\'').trim_matches('"').trim();
            if !name.is_empty() {
                return name.to_string();
            }
        }

        let cfg = xdg_config_home();
        for candidate in [
            cfg.join("gtk-4.0/settings.ini"),
            cfg.join("gtk-3.0/settings.ini"),
        ] {
            if let Some(name) = read_gtk_ini_theme(&candidate) {
                return name;
            }
        }
        if let Some(name) = read_gtk_ini_theme(&home_dir_ref().join(".gtkrc-2.0")) {
            return name;
        }
        if let Some(name) = read_kdeglobals_theme(&cfg.join("kdeglobals")) {
            return name;
        }

        "Adwaita".to_string()
    }

    fn current_icon_theme_name() -> String {
        if let Some(name) = ACTIVE_THEME_NAME.read().as_ref() {
            return name.clone();
        }
        let queried = query_linux_icon_theme();
        *ACTIVE_THEME_NAME.write() = Some(queried.clone());
        queried
    }

    fn xdg_icon_base_dirs() -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        dirs.push(home_dir_ref().join(".icons"));
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir_ref().join(".local/share"));
        dirs.push(data_home.join("icons"));

        let data_dirs = std::env::var("XDG_DATA_DIRS")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
        for entry in data_dirs.split(':').filter(|s| !s.is_empty()) {
            dirs.push(Path::new(entry).join("icons"));
        }
        dirs
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum DirKind {
        Fixed,
        Scalable,
        Threshold,
    }

    #[derive(Debug, Clone)]
    struct ThemeDirSpec {
        subdir: String,
        size: u32,
        scale: u32,
        kind: DirKind,
        min_size: u32,
        max_size: u32,
        threshold: u32,
        context: String,
    }

    impl ThemeDirSpec {
        fn is_symbolic_or_ignored(&self) -> bool {
            let ctx = self.context.to_ascii_lowercase();
            if matches!(
                ctx.as_str(),
                "symbolic" | "animations" | "emblems" | "emotes" | "status" | "actions" | "ui"
            ) {
                return true;
            }
            let sub = self.subdir.to_ascii_lowercase();
            sub.contains("symbolic")
                || sub.ends_with("/actions")
                || sub.ends_with("/animations")
                || sub.ends_with("/emblems")
                || sub.ends_with("/emotes")
                || sub.ends_with("/panel")
                || sub.ends_with("/status")
                || sub.ends_with("/ui")
        }

        fn context_priority(&self) -> u8 {
            match self.context.to_ascii_lowercase().as_str() {
                "places" | "mimetypes" | "devices" | "filesystems" => 0,
                "legacy" => 2,
                _ => 1,
            }
        }

        fn score_for_target(&self, target: u32) -> (u8, u8, u32, u32) {
            let eff_min = self.min_size.saturating_mul(self.scale);
            let eff_max = self.max_size.saturating_mul(self.scale);
            let eff_size = self.size.saturating_mul(self.scale);
            let size_tier = if eff_max >= 128 {
                0
            } else if eff_max >= 64 {
                1
            } else if eff_max >= 32 {
                2
            } else {
                3
            };

            let distance = match self.kind {
                DirKind::Scalable => {
                    if target >= eff_min && target <= eff_max {
                        0
                    } else if target < eff_min {
                        eff_min - target
                    } else {
                        target - eff_max
                    }
                }
                DirKind::Threshold => {
                    let thr = self.threshold.saturating_mul(self.scale);
                    if eff_size.abs_diff(target) <= thr {
                        0
                    } else {
                        eff_size.abs_diff(target)
                    }
                }
                DirKind::Fixed => eff_size.abs_diff(target),
            };

            let ideal_tie_breaker = eff_size.abs_diff(target);
            (
                self.context_priority(),
                size_tier,
                distance,
                ideal_tie_breaker,
            )
        }
    }

    #[derive(Debug)]
    struct ParsedIndexTheme {
        inherits: Vec<String>,
        dirs: Vec<ThemeDirSpec>,
    }

    fn parse_index_theme_content(content: &str) -> ParsedIndexTheme {
        let mut inherits = Vec::new();
        let mut declared_dirs: HashSet<String> = HashSet::new();
        let mut sections: HashMap<String, HashMap<String, String>> = HashMap::new();
        let mut current_section: Option<String> = None;

        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                current_section = Some(line[1..line.len() - 1].to_string());
                continue;
            }
            if let Some((k, v)) = line.split_once('=')
                && let Some(ref sec) = current_section
            {
                let key = k.trim().to_string();
                let val = v.trim().to_string();
                if sec == "Icon Theme" {
                    if key == "Inherits" {
                        for inh in val.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                            inherits.push(inh.to_string());
                        }
                    } else if key == "Directories" || key == "ScaledDirectories" {
                        for dir in val.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                            declared_dirs.insert(dir.to_string());
                        }
                    }
                } else {
                    sections.entry(sec.clone()).or_default().insert(key, val);
                }
            }
        }

        let mut dirs = Vec::new();
        for subdir in declared_dirs {
            let Some(props) = sections.get(&subdir) else {
                continue;
            };
            let Some(size) = props.get("Size").and_then(|s| s.parse::<u32>().ok()) else {
                continue;
            };
            let scale = props
                .get("Scale")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(1)
                .max(1);
            let kind = match props.get("Type").map(String::as_str) {
                Some("Fixed") => DirKind::Fixed,
                Some("Scalable") => DirKind::Scalable,
                _ => DirKind::Threshold,
            };
            let min_size = props
                .get("MinSize")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(size);
            let max_size = props
                .get("MaxSize")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(size);
            let threshold = props
                .get("Threshold")
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(2);
            let context = props.get("Context").cloned().unwrap_or_default();

            let spec = ThemeDirSpec {
                subdir,
                size,
                scale,
                kind,
                min_size,
                max_size,
                threshold,
                context,
            };
            if !spec.is_symbolic_or_ignored() {
                dirs.push(spec);
            }
        }

        dirs.sort_by_key(|d| d.score_for_target(256));
        ParsedIndexTheme { inherits, dirs }
    }

    #[derive(Debug)]
    struct ThemeIndex {
        inherits: Vec<String>,
        best_icons: HashMap<String, PathBuf>,
    }

    fn is_supported_theme_icon_ext(ext: &str) -> bool {
        matches!(
            ext.to_ascii_lowercase().as_str(),
            "png" | "svg" | "jpg" | "jpeg" | "webp"
        )
    }

    impl ThemeIndex {
        fn load(theme_name: &str, base_dirs: &[PathBuf]) -> Option<Arc<Self>> {
            let mut index_content = None;
            for base in base_dirs {
                let idx_path = base.join(theme_name).join("index.theme");
                if let Ok(raw) = fs::read_to_string(&idx_path) {
                    index_content = Some(raw);
                    break;
                }
            }
            let raw = index_content?;
            let parsed = parse_index_theme_content(&raw);
            let mut best_icons: HashMap<String, PathBuf> = HashMap::new();

            // `parsed.dirs` is already sorted from best to worst score for 64px, so the first
            // match encountered for an icon name (checking higher-priority base dirs first) wins.
            for dir_spec in &parsed.dirs {
                for base in base_dirs {
                    let dir_path = base.join(theme_name).join(&dir_spec.subdir);
                    let Ok(entries) = fs::read_dir(&dir_path) else {
                        continue;
                    };
                    for entry in entries.flatten() {
                        let p = entry.path();
                        let Some(ext) = p.extension().and_then(|e| e.to_str()) else {
                            continue;
                        };
                        if !is_supported_theme_icon_ext(ext) {
                            continue;
                        }
                        let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                            continue;
                        };
                        if stem.ends_with("-symbolic") {
                            continue;
                        }
                        if !best_icons.contains_key(stem) && p.is_file() {
                            best_icons.insert(stem.to_string(), p);
                        }
                    }
                }
            }

            Some(Arc::new(Self {
                inherits: parsed.inherits,
                best_icons,
            }))
        }
    }

    fn load_theme_cached(theme_name: &str, base_dirs: &[PathBuf]) -> Option<Arc<ThemeIndex>> {
        if let Some(cached) = THEME_CACHE.read().get(theme_name) {
            return cached.clone();
        }
        let loaded = ThemeIndex::load(theme_name, base_dirs);
        THEME_CACHE
            .write()
            .insert(theme_name.to_string(), loaded.clone());
        loaded
    }

    fn active_theme_chain() -> Vec<Arc<ThemeIndex>> {
        let name = current_icon_theme_name();
        if let Some((cached_name, chain)) = THEME_CHAIN_CACHE.read().as_ref()
            && cached_name == &name
        {
            return chain.clone();
        }

        let base_dirs = xdg_icon_base_dirs();
        let mut queue = VecDeque::new();
        let mut visited = HashSet::new();
        let mut chain = Vec::new();

        queue.push_back(name.clone());
        while let Some(next_name) = queue.pop_front() {
            if !visited.insert(next_name.clone()) {
                continue;
            }
            if let Some(theme) = load_theme_cached(&next_name, &base_dirs) {
                for inh in &theme.inherits {
                    if !visited.contains(inh) {
                        queue.push_back(inh.clone());
                    }
                }
                chain.push(theme);
            }
        }
        for fallback in ["Adwaita", "hicolor"] {
            if !visited.contains(fallback)
                && let Some(theme) = load_theme_cached(fallback, &base_dirs)
            {
                chain.push(theme);
            }
        }

        *THEME_CHAIN_CACHE.write() = Some((name, chain.clone()));
        chain
    }

    fn resolve_icon_names(candidates: &[String]) -> Option<PathBuf> {
        let chain = active_theme_chain();
        for theme in &chain {
            for name in candidates {
                if let Some(path) = theme.best_icons.get(name) {
                    return Some(path.clone());
                }
            }
        }
        None
    }

    #[derive(Debug, Default)]
    struct MimeDb {
        literals: HashMap<String, (u32, String)>,
        suffix_globs: Vec<(u32, String, String)>,
        extensions: HashMap<String, (u32, String)>,
        icons: HashMap<String, String>,
        generic_icons: HashMap<String, String>,
        subclasses: HashMap<String, Vec<String>>,
    }

    impl MimeDb {
        fn load() -> Self {
            let mut db = Self::default();
            let mut roots = Vec::new();
            let data_dirs = std::env::var("XDG_DATA_DIRS")
                .ok()
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
            for entry in data_dirs.split(':').filter(|s| !s.is_empty()) {
                roots.push(Path::new(entry).join("mime"));
            }
            let data_home = std::env::var_os("XDG_DATA_HOME")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| home_dir_ref().join(".local/share"));
            roots.push(data_home.join("mime"));

            for root in roots {
                if let Ok(raw) = fs::read_to_string(root.join("globs2")) {
                    db.ingest_globs2(&raw);
                }
                if let Ok(raw) = fs::read_to_string(root.join("icons")) {
                    db.ingest_icon_map(&raw, false);
                }
                if let Ok(raw) = fs::read_to_string(root.join("generic-icons")) {
                    db.ingest_icon_map(&raw, true);
                }
                if let Ok(raw) = fs::read_to_string(root.join("subclasses")) {
                    db.ingest_subclasses(&raw);
                }
            }

            db.suffix_globs
                .sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.len().cmp(&a.1.len())));
            db
        }

        fn ingest_globs2(&mut self, content: &str) {
            for line in content.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let mut parts = line.splitn(4, ':');
                let Some(weight_s) = parts.next() else {
                    continue;
                };
                let Some(mime) = parts.next() else {
                    continue;
                };
                let Some(pattern) = parts.next() else {
                    continue;
                };
                let Ok(weight) = weight_s.parse::<u32>() else {
                    continue;
                };
                if let Some(rest) = pattern.strip_prefix("*.") {
                    if !rest.contains('*') && !rest.contains('?') && !rest.contains('[') {
                        if !rest.contains('.') {
                            let key = rest.to_ascii_lowercase();
                            let replace =
                                self.extensions.get(&key).is_none_or(|(w, _)| weight >= *w);
                            if replace {
                                self.extensions.insert(key, (weight, mime.to_string()));
                            }
                        } else {
                            self.suffix_globs.push((
                                weight,
                                format!(".{}", rest.to_ascii_lowercase()),
                                mime.to_string(),
                            ));
                        }
                    }
                } else if !pattern.contains('*') && !pattern.contains('?') && !pattern.contains('[')
                {
                    let key = pattern.to_ascii_lowercase();
                    let replace = self.literals.get(&key).is_none_or(|(w, _)| weight >= *w);
                    if replace {
                        self.literals.insert(key, (weight, mime.to_string()));
                    }
                }
            }
        }

        fn ingest_icon_map(&mut self, content: &str, generic: bool) {
            let target = if generic {
                &mut self.generic_icons
            } else {
                &mut self.icons
            };
            for line in content.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                if let Some((mime, icon)) = line.split_once(':')
                    && !mime.is_empty()
                    && !icon.is_empty()
                {
                    target.insert(mime.trim().to_string(), icon.trim().to_string());
                }
            }
        }

        fn ingest_subclasses(&mut self, content: &str) {
            for line in content.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                if let Some((child, parent)) = line.split_once(char::is_whitespace) {
                    let parent = parent.trim();
                    if !child.is_empty() && !parent.is_empty() {
                        self.subclasses
                            .entry(child.trim().to_string())
                            .or_default()
                            .push(parent.to_string());
                    }
                }
            }
        }

        fn mime_for_filename(&self, filename: &str) -> Option<&str> {
            let lower = filename.to_ascii_lowercase();
            if let Some((_, mime)) = self.literals.get(&lower) {
                return Some(mime.as_str());
            }
            for (_, suffix, mime) in &self.suffix_globs {
                if lower.ends_with(suffix.as_str()) {
                    return Some(mime.as_str());
                }
            }
            if let Some((_, ext)) = lower.rsplit_once('.')
                && let Some((_, mime)) = self.extensions.get(ext)
            {
                return Some(mime.as_str());
            }
            None
        }

        fn icon_candidates_for_mime(&self, mime: &str) -> Vec<String> {
            let mut out = Vec::new();
            let mut seen = HashSet::new();
            let mut push = |name: String| {
                if seen.insert(name.clone()) {
                    out.push(name);
                }
            };

            if let Some(icon) = self.icons.get(mime) {
                push(icon.clone());
            }
            push(mime.replace('/', "-"));
            if let Some(gen_icon) = self.generic_icons.get(mime) {
                push(gen_icon.clone());
            }

            let mut queue = VecDeque::new();
            let mut visited_mimes = HashSet::new();
            visited_mimes.insert(mime.to_string());
            if let Some(parents) = self.subclasses.get(mime) {
                for p in parents {
                    queue.push_back((p.clone(), 0u8));
                }
            }
            while let Some((parent, depth)) = queue.pop_front() {
                if depth >= 4 || !visited_mimes.insert(parent.clone()) {
                    continue;
                }
                if let Some(icon) = self.icons.get(&parent) {
                    push(icon.clone());
                }
                push(parent.replace('/', "-"));
                if let Some(gen_icon) = self.generic_icons.get(&parent) {
                    push(gen_icon.clone());
                }
                if let Some(next_parents) = self.subclasses.get(&parent) {
                    for np in next_parents {
                        queue.push_back((np.clone(), depth + 1));
                    }
                }
            }

            if let Some((media, _)) = mime.split_once('/') {
                push(format!("{media}-x-generic"));
            }
            push("application-x-generic".to_string());
            out
        }
    }

    fn mime_db() -> &'static MimeDb {
        static MIME_DB: OnceLock<MimeDb> = OnceLock::new();
        MIME_DB.get_or_init(MimeDb::load)
    }

    fn folder_icon_candidates(entry: &FileEntry) -> Vec<String> {
        let dirs = standard_dirs();
        let names: &[&str] = if entry.path == dirs.home {
            &[
                "user-home",
                "folder-home",
                "folder_home",
                "gnome-fs-home",
                "folder",
            ]
        } else if dirs.desktop.as_ref() == Some(&entry.path) {
            &[
                "user-desktop",
                "desktop",
                "folder-desktop",
                "gnome-fs-desktop",
                "folder",
            ]
        } else if dirs.documents.as_ref() == Some(&entry.path) {
            &["folder-documents", "folder"]
        } else if dirs.downloads.as_ref() == Some(&entry.path) {
            &["folder-download", "folder-downloads", "folder"]
        } else if dirs.music.as_ref() == Some(&entry.path) {
            &["folder-music", "folder-sound", "folder"]
        } else if dirs.pictures.as_ref() == Some(&entry.path) {
            &["folder-pictures", "folder-images", "folder"]
        } else if dirs.videos.as_ref() == Some(&entry.path) {
            &["folder-videos", "folder-video", "folder"]
        } else if dirs.public.as_ref() == Some(&entry.path) {
            &["folder-publicshare", "folder-public", "folder"]
        } else if dirs.templates.as_ref() == Some(&entry.path) {
            &["folder-templates", "folder"]
        } else {
            &["folder", "inode-directory", "gtk-directory"]
        };
        names.iter().map(|s| (*s).to_string()).collect()
    }

    fn is_executable_file(path: &Path) -> bool {
        fs::metadata(path)
            .map(|m| m.is_file() && (m.permissions().mode() & 0o111) != 0)
            .unwrap_or(false)
    }

    fn file_icon_candidates(entry: &FileEntry) -> Vec<String> {
        let db = mime_db();
        if let Some(mime) = db.mime_for_filename(&entry.name) {
            return db.icon_candidates_for_mime(mime);
        }

        if is_executable_file(&entry.path) {
            return vec![
                "application-x-executable".to_string(),
                "application-x-generic".to_string(),
            ];
        }

        let fallback: &[&str] = match entry.category {
            FileCategory::Folder => &["folder"],
            FileCategory::Image => &["image-x-generic", "application-x-generic"],
            FileCategory::Audio => &["audio-x-generic", "application-x-generic"],
            FileCategory::Video => &["video-x-generic", "application-x-generic"],
            FileCategory::Code => &["text-x-script", "text-x-generic", "application-x-generic"],
            FileCategory::Text => &["text-x-generic", "text-plain", "application-x-generic"],
            FileCategory::Pdf => &[
                "application-pdf",
                "x-office-document",
                "application-x-generic",
            ],
            FileCategory::Archive => &[
                "package-x-generic",
                "application-x-archive",
                "application-x-generic",
            ],
            FileCategory::Other => &["application-x-generic", "text-x-generic"],
        };
        fallback.iter().map(|s| (*s).to_string()).collect()
    }

    pub fn resolve_icon_path(entry: &FileEntry) -> Option<PathBuf> {
        let candidates = if entry.is_dir {
            folder_icon_candidates(entry)
        } else {
            file_icon_candidates(entry)
        };
        resolve_icon_names(&candidates)
    }

    pub fn is_raster_path(path: &Path) -> bool {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| !ext.eq_ignore_ascii_case("svg"))
    }

    pub fn svg_cache_key(svg_path: &Path) -> Option<VideoThumbKey> {
        let meta = fs::metadata(svg_path).ok()?;
        let mtime_nanos = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        Some((
            svg_path.to_path_buf(),
            meta.len() ^ 0x5359_5356,
            mtime_nanos,
        ))
    }

    pub fn resolve_generic_icon(is_dir: bool) -> Option<PathBuf> {
        let candidates = if is_dir {
            vec![
                "folder".to_string(),
                "inode-directory".to_string(),
                "gtk-directory".to_string(),
            ]
        } else {
            vec![
                "text-x-generic".to_string(),
                "application-x-generic".to_string(),
            ]
        };
        let path = resolve_icon_names(&candidates)?;
        if is_raster_path(&path) {
            Some(path)
        } else {
            let key = svg_cache_key(&path)?;
            existing_cached_thumbnail(&key)
        }
    }

    #[cfg(test)]
    pub(super) fn parse_globs2_and_lookup(
        globs2: &str,
        generic_icons: &str,
        subclasses: &str,
        filename: &str,
    ) -> Vec<String> {
        let mut db = MimeDb::default();
        db.ingest_globs2(globs2);
        db.ingest_icon_map(generic_icons, true);
        db.ingest_subclasses(subclasses);
        db.suffix_globs
            .sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.len().cmp(&a.1.len())));
        db.mime_for_filename(filename)
            .map(|m| db.icon_candidates_for_mime(m))
            .unwrap_or_default()
    }

    #[cfg(test)]
    pub(super) fn parse_index_theme_dirs(content: &str) -> (Vec<String>, Vec<(String, u32)>) {
        let parsed = parse_index_theme_content(content);
        let dirs = parsed
            .dirs
            .into_iter()
            .map(|d| (d.subdir, d.size))
            .collect();
        (parsed.inherits, dirs)
    }
}

#[cfg(target_os = "linux")]
pub fn resolve_linux_raster_icon(entry: &FileEntry) -> Option<PathBuf> {
    let path = linux::resolve_icon_path(entry)?;
    linux::is_raster_path(&path).then_some(path)
}

#[cfg(target_os = "linux")]
pub fn resolve_linux_generic_icon(is_dir: bool) -> Option<PathBuf> {
    linux::resolve_generic_icon(is_dir)
}

#[cfg(target_os = "linux")]
pub fn system_icon_task(entry: &FileEntry) -> Option<(VideoThumbKey, SystemIconSource)> {
    let path = linux::resolve_icon_path(entry)?;
    if linux::is_raster_path(&path) {
        return None;
    }
    let key = linux::svg_cache_key(&path)?;
    Some((key, SystemIconSource::LinuxSvg(path)))
}

#[cfg(target_os = "linux")]
pub fn invalidate_linux_icon_theme_cache() {
    linux::invalidate_icon_theme_cache();
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::linux::*;

    #[test]
    fn globs2_matches_double_extension_before_single_and_includes_subclasses() {
        let globs2 = "\
60:application/x-gzip:*.gz
70:application/x-compressed-tar:*.tar.gz
60:text/x-python:*.py
50:text/x-makefile:Makefile
";
        let generic = "application/x-compressed-tar:package-x-generic\n";
        let subclasses = "text/x-python text/plain\n";

        let tar_candidates = parse_globs2_and_lookup(globs2, generic, subclasses, "backup.tar.gz");
        assert_eq!(tar_candidates[0], "application-x-compressed-tar");
        assert!(tar_candidates.contains(&"package-x-generic".to_string()));

        let py_candidates = parse_globs2_and_lookup(globs2, generic, subclasses, "script.py");
        assert_eq!(py_candidates[0], "text-x-python");
        assert!(py_candidates.contains(&"text-plain".to_string()));
        assert!(py_candidates.contains(&"text-x-generic".to_string()));

        let make_candidates = parse_globs2_and_lookup(globs2, generic, subclasses, "Makefile");
        assert_eq!(make_candidates[0], "text-x-makefile");
    }

    #[test]
    fn index_theme_skips_symbolic_and_prefers_high_res_over_64_and_16() {
        let content = "\
[Icon Theme]
Name=Sample
Inherits=Adwaita,hicolor
Directories=16x16/places,places/64,places/128@2x,legacy/256,scalable/places,symbolic/places

[16x16/places]
Context=Places
Size=16
Type=Fixed

[places/64]
Context=Places
Size=64
Type=Fixed

[places/128@2x]
Context=Places
Size=128
Scale=2
Type=Fixed

[legacy/256]
Context=Legacy
Size=256
Type=Fixed

[scalable/places]
Context=Places
Size=128
MinSize=8
MaxSize=512
Type=Scalable

[symbolic/places]
Context=Symbolic
Size=16
Type=Scalable
";
        let (inherits, dirs) = parse_index_theme_dirs(content);
        assert_eq!(inherits, vec!["Adwaita", "hicolor"]);
        assert_eq!(dirs.len(), 5);
        assert!(!dirs.iter().any(|(d, _)| d.contains("symbolic")));
        assert!(matches!(
            dirs[0].0.as_str(),
            "places/128@2x" | "scalable/places"
        ));
        assert!(
            dirs.iter().position(|(d, _)| d == "places/128@2x").unwrap()
                < dirs.iter().position(|(d, _)| d == "places/64").unwrap()
        );
        assert!(
            dirs.iter().position(|(d, _)| d == "places/64").unwrap()
                < dirs.iter().position(|(d, _)| d == "16x16/places").unwrap()
        );
        assert_eq!(dirs.last().unwrap().0, "legacy/256");
    }
}
