use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use walkdir::WalkDir;

fn normalize_macos_path(path: &Path) -> String {
    let mut s = path.to_string_lossy().replace('\\', "/");

    let mut collapsed = String::with_capacity(s.len());
    let mut prev_sep = false;
    for ch in s.chars() {
        if ch == '/' {
            if !prev_sep {
                collapsed.push(ch);
            }
            prev_sep = true;
        } else {
            collapsed.push(ch);
            prev_sep = false;
        }
    }
    s = collapsed;

    while s.len() > 1 && s.ends_with('/') {
        s.pop();
    }

    s.make_ascii_lowercase();
    s
}

fn is_path_within(candidate: &str, root: &str) -> bool {
    if candidate == root {
        return true;
    }
    if let Some(rest) = candidate.strip_prefix(root) {
        return root.ends_with('/') || rest.starts_with('/');
    }
    false
}

pub fn is_protected_for_home(path: &Path, home: &Path) -> bool {
    let norm = normalize_macos_path(path);
    if norm.is_empty() {
        return false;
    }
    if norm == "/" {
        return true;
    }

    let home_norm = normalize_macos_path(home);
    if !home_norm.is_empty() && is_path_within(&home_norm, &norm) {
        // Protects home directory itself and every ancestor (e.g. /Users).
        return true;
    }

    const EXACT: &[&str] = &[
        "/applications",
        "/library",
        "/library/application support",
        "/library/preferences",
        "/system",
        "/users",
        "/volumes",
        "/bin",
        "/boot",
        "/cores",
        "/dev",
        "/etc",
        "/home",
        "/lib",
        "/lib64",
        "/opt",
        "/pkg",
        "/private",
        "/private/etc",
        "/private/tmp",
        "/private/var",
        "/proc",
        "/root",
        "/run",
        "/sbin",
        "/sys",
        "/tmp",
        "/usr",
        "/var",
    ];
    const SUBTREE: &[&str] = &[
        "/system",
        "/bin",
        "/boot",
        "/sbin",
        "/dev",
        "/proc",
        "/sys",
        "/usr/bin",
        "/usr/lib",
        "/usr/libexec",
        "/usr/sbin",
        "/usr/share",
        "/private/var/db",
        "/private/var/vm",
    ];
    EXACT.contains(&norm.as_str()) || SUBTREE.iter().any(|root| is_path_within(&norm, root))
}

pub fn is_protected_system_path(path: &Path) -> bool {
    is_protected_for_home(path, &crate::config::home_dir())
}

pub fn ensure_mutable_path(path: &Path) -> Result<()> {
    if is_protected_system_path(path) {
        return Err(anyhow!(
            "Cannot modify or delete protected system folder \"{}\".",
            path.display()
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardMode {
    Copy,
    Cut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictAction {
    Replace,
    Skip,
    Rename(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferKind {
    Copy,
    Move,
}

#[derive(Debug, Clone)]
pub struct TransferBatch {
    pub kind: TransferKind,
    pub remaining_sources: Vec<PathBuf>,
    pub dest_dir: PathBuf,
    pub apply_all: Option<ConflictAction>,
    pub affected: Vec<PathBuf>,
    pub moved_pairs: Vec<(PathBuf, PathBuf)>,
    pub clear_clipboard_on_finish: bool,
    pub tab_id: u64,
}

#[derive(Debug, Clone)]
pub struct TransferProgress {
    pub kind: TransferKind,
    pub total_items: usize,
    pub done_items: usize,
    pub total_bytes: u64,
    pub copied_bytes: u64,
    pub current_name: String,
}

#[derive(Debug, Clone)]
pub enum TransferStep {
    Completed,
    Conflict { src: PathBuf, dest: PathBuf },
}

impl TransferBatch {
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn advance(&mut self, next_resolution: Option<ConflictAction>) -> Result<TransferStep> {
        self.advance_with_progress(next_resolution, |_| {})
    }

    pub fn advance_with_progress<F>(
        &mut self,
        mut next_resolution: Option<ConflictAction>,
        mut on_progress: F,
    ) -> Result<TransferStep>
    where
        F: FnMut(&TransferProgress),
    {
        if !self.dest_dir.is_dir() {
            return Err(anyhow!("Destination is not a folder."));
        }
        let (total_items, total_bytes) = measure_sources(&self.remaining_sources);
        let mut progress = TransferProgress {
            kind: self.kind,
            total_items,
            done_items: 0,
            total_bytes,
            copied_bytes: 0,
            current_name: String::new(),
        };
        let mut last_emit = std::time::Instant::now();
        on_progress(&progress);

        while let Some(src) = self.remaining_sources.first().cloned() {
            if !src.exists() && fs::symlink_metadata(&src).is_err() {
                self.remaining_sources.remove(0);
                next_resolution = None;
                continue;
            }
            let Some(name) = src.file_name().and_then(|n| n.to_str()) else {
                self.remaining_sources.remove(0);
                next_resolution = None;
                continue;
            };

            let same_parent = src.parent() == Some(self.dest_dir.as_path());
            if self.kind == TransferKind::Move && (src == self.dest_dir || same_parent) {
                self.remaining_sources.remove(0);
                next_resolution = None;
                continue;
            }
            if self.dest_dir.starts_with(&src) && src.is_dir() {
                return Err(anyhow!("Cannot copy or move a folder into itself."));
            }

            if self.kind == TransferKind::Move {
                ensure_mutable_path(&src)?;
            }

            let mut dest = if self.kind == TransferKind::Copy && same_parent {
                unique_destination(&self.dest_dir, name, src.is_dir())
            } else {
                self.dest_dir.join(name)
            };
            if !(self.kind == TransferKind::Copy && same_parent)
                && fs::symlink_metadata(&dest).is_ok()
            {
                let action = next_resolution.take().or_else(|| self.apply_all.clone());
                match action {
                    None => {
                        return Ok(TransferStep::Conflict { src, dest });
                    }
                    Some(ConflictAction::Skip) => {
                        self.remaining_sources.remove(0);
                        continue;
                    }
                    Some(ConflictAction::Replace) => {
                        if dest == src {
                            self.remaining_sources.remove(0);
                            continue;
                        }
                        ensure_mutable_path(&dest)?;
                        delete_permanently_single(&dest)?;
                    }
                    Some(ConflictAction::Rename(new_name)) => {
                        let clean = validate_filename(&new_name)?;
                        dest = self.dest_dir.join(clean);
                        if fs::symlink_metadata(&dest).is_ok() {
                            return Ok(TransferStep::Conflict { src, dest });
                        }
                    }
                }
            } else {
                next_resolution = None;
            }

            progress.current_name = name.to_string();
            on_progress(&progress);

            match self.kind {
                TransferKind::Copy => {
                    copy_recursive_with_progress(
                        &src,
                        &dest,
                        &mut progress,
                        &mut last_emit,
                        &mut on_progress,
                    )?;
                }
                TransferKind::Move => {
                    if fs::rename(&src, &dest).is_err() {
                        copy_recursive_with_progress(
                            &src,
                            &dest,
                            &mut progress,
                            &mut last_emit,
                            &mut on_progress,
                        )?;
                        delete_permanently_single(&src)?;
                    } else {
                        let (_, item_bytes) = measure_single(&dest);
                        progress.copied_bytes = progress.copied_bytes.saturating_add(item_bytes);
                        progress.done_items += 1;
                    }
                    self.moved_pairs.push((src.clone(), dest.clone()));
                }
            }
            on_progress(&progress);
            self.affected.push(dest);
            self.remaining_sources.remove(0);
        }
        Ok(TransferStep::Completed)
    }
}

#[derive(Debug, Clone)]
pub struct FileClipboard {
    pub mode: ClipboardMode,
    pub paths: Vec<PathBuf>,
}

pub fn open_with_default_app(path: &Path) -> Result<()> {
    open::that_detached(path).with_context(|| format!("Failed to open {}", path.display()))
}

#[cfg(target_os = "linux")]
fn unescape_proc_mount_path(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && i + 3 < bytes.len()
            && bytes[i + 1..i + 4]
                .iter()
                .all(|b| (b'0'..=b'7').contains(b))
        {
            if let Ok(oct) = u8::from_str_radix(&raw[i + 1..i + 4], 8) {
                out.push(oct as char);
                i += 4;
                continue;
            }
        }
        let ch = raw[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(target_os = "linux")]
fn find_linux_mount_point_for_device(device: &str) -> Option<PathBuf> {
    let target_canon = fs::canonicalize(device).ok();
    let content = fs::read_to_string("/proc/mounts").ok()?;
    for line in content.lines() {
        let mut parts = line.split_whitespace();
        let Some(dev) = parts.next() else { continue };
        let Some(mp) = parts.next() else { continue };
        let matches = dev == device
            || target_canon
                .as_ref()
                .is_some_and(|tc| fs::canonicalize(dev).ok().as_ref() == Some(tc));
        if matches {
            return Some(PathBuf::from(unescape_proc_mount_path(mp)));
        }
    }
    None
}

#[cfg(target_os = "linux")]
pub fn mount_volume(device: &str) -> Result<PathBuf> {
    let out = std::process::Command::new("gio")
        .args(["mount", "-d", device])
        .output()
        .or_else(|_| {
            std::process::Command::new("udisksctl")
                .args(["mount", "-b", device])
                .output()
        })
        .with_context(|| format!("Failed to mount {device}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(anyhow!(if err.is_empty() {
            format!("Unable to mount {device}")
        } else {
            err
        }));
    }

    for _ in 0..10 {
        if let Some(mp) = find_linux_mount_point_for_device(device) {
            return Ok(mp);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    Err(anyhow!("Mounted {device}, but mount point was not found."))
}

#[cfg(target_os = "macos")]
pub fn mount_volume(device: &str) -> Result<PathBuf> {
    let out = std::process::Command::new("diskutil")
        .args(["mount", device])
        .output()
        .with_context(|| format!("Failed to mount {device}"))?;

    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(anyhow!(if err.is_empty() {
            format!("Unable to mount {device}")
        } else {
            err
        }));
    }

    if let Ok(info) = std::process::Command::new("diskutil")
        .args(["info", device])
        .output()
        && info.status.success()
    {
        let text = String::from_utf8_lossy(&info.stdout);
        for line in text.lines() {
            if let Some(rest) = line.trim().strip_prefix("Mount Point:") {
                let mp = rest.trim();
                if !mp.is_empty() {
                    return Ok(PathBuf::from(mp));
                }
            }
        }
    }

    for vol in crate::fs_model::list_volumes() {
        if vol.device.as_deref() == Some(device)
            && let Some(mp) = vol.mount_point
        {
            return Ok(mp);
        }
    }

    Err(anyhow!("Mounted {device}, but mount point was not found."))
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn mount_volume(device: &str) -> Result<PathBuf> {
    Err(anyhow!(
        "Mounting {device} is not supported on this platform."
    ))
}

#[cfg(target_os = "macos")]
pub fn open_in_terminal(dir: &Path) -> Result<()> {
    let dir_str = dir.to_string_lossy().into_owned();
    if std::process::Command::new("open")
        .args([
            "-na",
            "Velocitty",
            "--args",
            "--new-window",
            "--working-directory",
            &dir_str,
        ])
        .status()
        .is_ok_and(|s| s.success())
    {
        return Ok(());
    }
    std::process::Command::new("open")
        .args(["-na", "Terminal", &dir_str])
        .spawn()
        .context("Failed to launch Terminal")?;
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn open_in_terminal(dir: &Path) -> Result<()> {
    if let Ok(term) = std::env::var("TERMINAL") {
        let term = term.trim();
        if !term.is_empty()
            && std::process::Command::new(term)
                .current_dir(dir)
                .spawn()
                .is_ok()
        {
            return Ok(());
        }
    }

    let dir_str = dir.to_string_lossy().into_owned();
    let candidates: &[(&str, &[&str])] = &[
        ("xdg-terminal-exec", &[]),
        ("ptyxis", &["--working-directory", &dir_str]),
        ("kgx", &["--working-directory", &dir_str]),
        ("gnome-terminal", &["--working-directory", &dir_str]),
        ("konsole", &["--workdir", &dir_str]),
        ("xfce4-terminal", &["--working-directory", &dir_str]),
        ("kitty", &["--directory", &dir_str]),
        ("alacritty", &["--working-directory", &dir_str]),
        ("wezterm", &["start", "--cwd", &dir_str]),
        ("foot", &["--working-directory", &dir_str]),
        ("tilix", &["--working-directory", &dir_str]),
        ("terminator", &["--working-directory", &dir_str]),
        ("mate-terminal", &["--working-directory", &dir_str]),
        ("x-terminal-emulator", &[]),
        ("xterm", &[]),
    ];

    for &(bin, args) in candidates {
        let mut cmd = std::process::Command::new(bin);
        cmd.args(args).current_dir(dir);
        if cmd.spawn().is_ok() {
            return Ok(());
        }
    }

    Err(anyhow!("Failed to launch Terminal"))
}

pub fn create_folder(parent: &Path, name: &str) -> Result<PathBuf> {
    let clean = validate_filename(name)?;
    let target = parent.join(clean);
    if target.exists() {
        return Err(anyhow!("An item named \"{}\" already exists.", clean));
    }
    fs::create_dir(&target).with_context(|| format!("Failed to create {}", target.display()))?;
    Ok(target)
}

pub fn create_empty_document(parent: &Path, base_name: &str) -> Result<PathBuf> {
    let target = unique_destination(parent, base_name, false);
    fs::File::create(&target).with_context(|| format!("Failed to create {}", target.display()))?;
    Ok(target)
}

pub fn rename_item(path: &Path, new_name: &str) -> Result<PathBuf> {
    ensure_mutable_path(path)?;
    let clean = validate_filename(new_name)?;
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("Cannot rename root path"))?;
    let target = parent.join(clean);
    if target == path {
        return Ok(target);
    }
    if target.exists() {
        return Err(anyhow!("An item named \"{}\" already exists.", clean));
    }
    fs::rename(path, &target).with_context(|| format!("Failed to rename {}", path.display()))?;
    Ok(target)
}

pub fn duplicate_items(paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut created = Vec::new();
    for src in paths {
        let Some(parent) = src.parent() else {
            continue;
        };
        let name = src
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| anyhow!("Invalid file name"))?;
        let dest = unique_destination(parent, name, true);
        copy_recursive(src, &dest)?;
        created.push(dest);
    }
    Ok(created)
}

#[allow(dead_code)]
pub fn paste_items(clipboard: &FileClipboard, dest_dir: &Path) -> Result<(Vec<PathBuf>, bool)> {
    let mut affected = Vec::new();
    for src in &clipboard.paths {
        if !src.exists() {
            continue;
        }
        let Some(name) = src.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let mut dest = dest_dir.join(name);
        if dest == *src {
            if clipboard.mode == ClipboardMode::Cut {
                continue;
            }
            dest = unique_destination(dest_dir, name, true);
        } else if fs::symlink_metadata(&dest).is_ok() {
            dest = unique_destination(dest_dir, name, false);
        }

        if dest.starts_with(src) && src.is_dir() {
            return Err(anyhow!("Cannot copy or move a folder into itself."));
        }

        match clipboard.mode {
            ClipboardMode::Copy => {
                copy_recursive(src, &dest)?;
            }
            ClipboardMode::Cut => {
                ensure_mutable_path(src)?;
                if fs::rename(src, &dest).is_err() {
                    copy_recursive(src, &dest)?;
                    delete_permanently_single(src)?;
                }
            }
        }
        affected.push(dest);
    }
    Ok((affected, clipboard.mode == ClipboardMode::Cut))
}

pub fn compress_items(paths: &[PathBuf]) -> Result<PathBuf> {
    if paths.is_empty() {
        return Err(anyhow!("No items selected to compress."));
    }
    let parent = paths[0]
        .parent()
        .ok_or_else(|| anyhow!("Cannot determine parent folder."))?;

    let base_name = if paths.len() == 1 {
        let p = &paths[0];
        let raw = p.file_name().and_then(|n| n.to_str()).unwrap_or("Archive");
        if p.is_dir() {
            format!("{raw}.zip")
        } else {
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or(raw);
            format!("{stem}.zip")
        }
    } else {
        "Archive.zip".to_string()
    };

    let dest_zip = unique_destination(parent, &base_name, false);

    #[cfg(target_os = "macos")]
    {
        if paths.len() == 1 {
            // Native macOS Finder Archive Utility compression via `ditto`.
            let out = std::process::Command::new("ditto")
                .args(["-c", "-k", "--sequesterRsrc", "--keepParent"])
                .arg(&paths[0])
                .arg(&dest_zip)
                .output()
                .context("Failed to launch ditto")?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                return Err(anyhow!(if err.is_empty() {
                    "Compression failed.".to_string()
                } else {
                    err
                }));
            }
        } else {
            let mut names = Vec::with_capacity(paths.len());
            for p in paths {
                let name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or_else(|| anyhow!("Invalid file name."))?;
                names.push(name.to_string());
            }
            let out = std::process::Command::new("/usr/bin/zip")
                .arg("-r")
                .arg("-q")
                .arg(&dest_zip)
                .args(&names)
                .current_dir(parent)
                .output()
                .context("Failed to launch zip")?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                return Err(anyhow!(if err.is_empty() {
                    "Compression failed.".to_string()
                } else {
                    err
                }));
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        let mut names = Vec::with_capacity(paths.len());
        for p in paths {
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or_else(|| anyhow!("Invalid file name."))?;
            names.push(name.to_string());
        }
        let out = std::process::Command::new("zip")
            .arg("-r")
            .arg("-q")
            .arg(&dest_zip)
            .args(&names)
            .current_dir(parent)
            .output()
            .context("Failed to launch zip")?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(anyhow!(if err.is_empty() {
                "Compression failed.".to_string()
            } else {
                err
            }));
        }
    }

    Ok(dest_zip)
}

#[allow(dead_code)]
pub fn move_items(paths: &[PathBuf], dest_dir: &Path) -> Result<Vec<PathBuf>> {
    if !dest_dir.is_dir() {
        return Err(anyhow!("Destination is not a folder."));
    }
    let mut moved = Vec::new();
    for src in paths {
        ensure_mutable_path(src)?;
        if !src.exists() && fs::symlink_metadata(src).is_err() {
            continue;
        }
        if src == dest_dir || src.parent() == Some(dest_dir) {
            continue;
        }
        if dest_dir.starts_with(src) && src.is_dir() {
            return Err(anyhow!("Cannot move a folder into itself."));
        }
        let Some(name) = src.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let mut dest = dest_dir.join(name);
        if fs::symlink_metadata(&dest).is_ok() {
            dest = unique_destination(dest_dir, name, false);
        }
        if fs::rename(src, &dest).is_err() {
            copy_recursive(src, &dest)?;
            delete_permanently_single(src)?;
        }
        moved.push(dest);
    }
    Ok(moved)
}

#[allow(dead_code)]
pub fn move_to_trash(paths: &[PathBuf]) -> Result<usize> {
    Ok(move_to_trash_tracked(paths)?.len())
}

pub fn move_to_trash_tracked(paths: &[PathBuf]) -> Result<Vec<(PathBuf, PathBuf)>> {
    for path in paths {
        ensure_mutable_path(path)?;
    }
    let mut trashed = Vec::new();
    for path in paths {
        if !path.exists() && fs::symlink_metadata(path).is_err() {
            continue;
        }
        let trash_dest = trash_single(path)?.unwrap_or_default();
        trashed.push((path.clone(), trash_dest));
    }
    Ok(trashed)
}

#[derive(Debug, Clone)]
pub enum UndoOp {
    CreateFolder {
        path: PathBuf,
    },
    CreateFile {
        path: PathBuf,
    },
    Rename {
        from: PathBuf,
        to: PathBuf,
    },
    Copy {
        created: Vec<PathBuf>,
        trashed: Vec<(PathBuf, PathBuf)>,
    },
    Move {
        pairs: Vec<(PathBuf, PathBuf)>,
    },
    Trash {
        items: Vec<(PathBuf, PathBuf)>,
    },
}

impl UndoOp {
    pub fn undo(&mut self) -> Result<()> {
        match self {
            UndoOp::CreateFolder { path } => {
                if path.is_dir() {
                    fs::remove_dir(&*path).with_context(|| {
                        format!("Failed to undo folder creation {}", path.display())
                    })?;
                }
            }
            UndoOp::CreateFile { path } => {
                if path.exists() {
                    fs::remove_file(&*path).with_context(|| {
                        format!("Failed to undo file creation {}", path.display())
                    })?;
                }
            }
            UndoOp::Rename { from, to } => {
                ensure_mutable_path(to)?;
                if from.exists() {
                    return Err(anyhow!("Destination already exists: {}", from.display()));
                }
                fs::rename(&*to, &*from)
                    .with_context(|| format!("Failed to undo rename {}", to.display()))?;
            }
            UndoOp::Copy { created, trashed } => {
                let mut pairs = Vec::new();
                for p in created.iter() {
                    if p.exists() || fs::symlink_metadata(p).is_ok() {
                        if let Some(t) = trash_single(p)? {
                            pairs.push((p.clone(), t));
                        }
                    }
                }
                *trashed = pairs;
            }
            UndoOp::Move { pairs } => {
                for (src, dst) in pairs.iter().rev() {
                    if !dst.exists() && fs::symlink_metadata(dst).is_err() {
                        continue;
                    }
                    ensure_mutable_path(dst)?;
                    if src.exists() {
                        return Err(anyhow!("Destination already exists: {}", src.display()));
                    }
                    if let Some(parent) = src.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    if fs::rename(dst, src).is_err() {
                        copy_recursive(dst, src)?;
                        delete_permanently_single(dst)?;
                    }
                }
            }
            UndoOp::Trash { items } => {
                for (orig, trash_path) in items.iter().rev() {
                    if trash_path.as_os_str().is_empty()
                        || (!trash_path.exists() && fs::symlink_metadata(trash_path).is_err())
                    {
                        continue;
                    }
                    if orig.exists() {
                        return Err(anyhow!("Destination already exists: {}", orig.display()));
                    }
                    if let Some(parent) = orig.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    if fs::rename(trash_path, orig).is_err() {
                        copy_recursive(trash_path, orig)?;
                        delete_permanently_single(trash_path)?;
                    }
                    #[cfg(target_os = "linux")]
                    remove_linux_trashinfo(trash_path);
                }
            }
        }
        Ok(())
    }

    pub fn redo(&mut self) -> Result<()> {
        match self {
            UndoOp::CreateFolder { path } => {
                fs::create_dir_all(&*path)
                    .with_context(|| format!("Failed to recreate {}", path.display()))?;
            }
            UndoOp::CreateFile { path } => {
                fs::File::create(&*path)
                    .with_context(|| format!("Failed to recreate {}", path.display()))?;
            }
            UndoOp::Rename { from, to } => {
                ensure_mutable_path(from)?;
                if to.exists() {
                    return Err(anyhow!("Destination already exists: {}", to.display()));
                }
                fs::rename(&*from, &*to)
                    .with_context(|| format!("Failed to redo rename {}", from.display()))?;
            }
            UndoOp::Copy { created, trashed } => {
                if !trashed.is_empty() {
                    let mut restored = Vec::new();
                    for (orig, trash_path) in trashed.iter() {
                        if trash_path.exists() && !orig.exists() {
                            if let Some(parent) = orig.parent() {
                                let _ = fs::create_dir_all(parent);
                            }
                            if fs::rename(trash_path, orig).is_err() {
                                copy_recursive(trash_path, orig)?;
                                delete_permanently_single(trash_path)?;
                            }
                            restored.push(orig.clone());
                        }
                    }
                    *created = restored;
                    trashed.clear();
                }
            }
            UndoOp::Move { pairs } => {
                for (src, dst) in pairs.iter() {
                    if !src.exists() && fs::symlink_metadata(src).is_err() {
                        continue;
                    }
                    ensure_mutable_path(src)?;
                    if dst.exists() {
                        return Err(anyhow!("Destination already exists: {}", dst.display()));
                    }
                    if let Some(parent) = dst.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    if fs::rename(src, dst).is_err() {
                        copy_recursive(src, dst)?;
                        delete_permanently_single(src)?;
                    }
                }
            }
            UndoOp::Trash { items } => {
                let mut next = Vec::with_capacity(items.len());
                for (orig, _) in items.iter() {
                    if orig.exists() || fs::symlink_metadata(orig).is_ok() {
                        let t = trash_single(orig)?.unwrap_or_default();
                        next.push((orig.clone(), t));
                    }
                }
                *items = next;
            }
        }
        Ok(())
    }
}

pub fn delete_permanently(paths: &[PathBuf]) -> Result<usize> {
    for path in paths {
        ensure_mutable_path(path)?;
    }
    let mut count = 0;
    for path in paths {
        delete_permanently_single(path)?;
        count += 1;
    }
    Ok(count)
}

pub fn empty_trash() -> Result<()> {
    let Some(trash_dir) = crate::fs_model::trash_files_dir() else {
        return Ok(());
    };
    if let Ok(rd) = fs::read_dir(&trash_dir) {
        for item in rd.flatten() {
            let _ = delete_permanently_single(&item.path());
        }
    }
    #[cfg(target_os = "linux")]
    {
        let info_dir = crate::fs_model::xdg_trash_base_dir().join("info");
        if let Ok(rd) = fs::read_dir(&info_dir) {
            for item in rd.flatten() {
                let _ = delete_permanently_single(&item.path());
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn restore_from_trash(paths: &[PathBuf]) -> Result<usize> {
    let mut restored = 0;
    let home = crate::config::home_dir();
    for p in paths {
        if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
            let dest = unique_destination(&home, name, false);
            if fs::rename(p, &dest).is_ok() {
                restored += 1;
            }
        }
    }
    Ok(restored)
}

#[cfg(target_os = "linux")]
pub fn restore_from_trash(paths: &[PathBuf]) -> Result<usize> {
    let mut restored = 0;
    let home = crate::config::home_dir();
    for p in paths {
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let target_parent_and_name = read_linux_trashinfo_original_path(p).and_then(|orig| {
            let parent = orig.parent()?.to_path_buf();
            let orig_name = orig.file_name()?.to_str()?.to_string();
            Some((parent, orig_name))
        });

        let dest = if let Some((parent, orig_name)) = target_parent_and_name {
            let _ = fs::create_dir_all(&parent);
            unique_destination(&parent, &orig_name, false)
        } else {
            unique_destination(&home, name, false)
        };

        let moved = if fs::rename(p, &dest).is_ok() {
            true
        } else if copy_recursive(p, &dest).is_ok() {
            let _ = delete_permanently_single(p);
            true
        } else {
            false
        };

        if moved {
            remove_linux_trashinfo(p);
            restored += 1;
        }
    }
    Ok(restored)
}

pub fn calculate_folder_stats(path: &Path) -> (u64, usize) {
    let mut total_bytes = 0u64;
    let mut item_count = 0usize;
    for entry in WalkDir::new(path)
        .min_depth(1)
        .follow_links(false)
        .into_iter()
        .flatten()
    {
        item_count += 1;
        if let Ok(meta) = entry.metadata()
            && meta.is_file()
        {
            total_bytes = total_bytes.saturating_add(meta.len());
        }
    }
    (total_bytes, item_count)
}

fn validate_filename(name: &str) -> Result<&str> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("Name cannot be empty."));
    }
    if trimmed == "." || trimmed == ".." {
        return Err(anyhow!("Invalid name."));
    }
    if trimmed.contains('/') {
        return Err(anyhow!("File names cannot contain path separators."));
    }
    Ok(trimmed)
}

pub fn unique_destination(parent: &Path, name: &str, prefer_copy_suffix: bool) -> PathBuf {
    let candidate = parent.join(name);
    if !prefer_copy_suffix && !candidate.exists() {
        return candidate;
    }

    let path_name = Path::new(name);
    let stem = path_name
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name);
    let ext = path_name.extension().and_then(|e| e.to_str());

    for n in 1..10_000 {
        let label = if prefer_copy_suffix {
            if n == 1 {
                format!("{} (copy)", stem)
            } else {
                format!("{} (copy {})", stem, n)
            }
        } else {
            format!("{} ({})", stem, n)
        };
        let filename = match ext {
            Some(e) if !e.is_empty() => format!("{}.{}", label, e),
            _ => label,
        };
        let cand = parent.join(filename);
        if !cand.exists() {
            return cand;
        }
    }
    parent.join(format!("{}_{}", name, std::process::id()))
}

fn measure_single(path: &Path) -> (usize, u64) {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return (0, 0);
    };
    if meta.file_type().is_symlink() {
        return (1, 0);
    }
    if meta.is_dir() {
        let mut items = 0usize;
        let mut bytes = 0u64;
        if let Ok(rd) = fs::read_dir(path) {
            for entry in rd.flatten() {
                let (c, b) = measure_single(&entry.path());
                items += c;
                bytes = bytes.saturating_add(b);
            }
        }
        (items.max(1), bytes)
    } else {
        (1, meta.len())
    }
}

fn measure_sources(sources: &[PathBuf]) -> (usize, u64) {
    let mut items = 0usize;
    let mut bytes = 0u64;
    for s in sources {
        let (c, b) = measure_single(s);
        items += c;
        bytes = bytes.saturating_add(b);
    }
    (items, bytes)
}

fn copy_file_chunked<F>(
    src: &Path,
    dst: &Path,
    meta: &fs::Metadata,
    progress: &mut TransferProgress,
    last_emit: &mut std::time::Instant,
    on_progress: &mut F,
) -> Result<()>
where
    F: FnMut(&TransferProgress),
{
    use std::io::{Read, Write};

    let mut reader = fs::File::open(src)?;
    let mut writer = fs::File::create(dst)?;
    let mut buf = vec![0u8; 128 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n])?;
        progress.copied_bytes = progress.copied_bytes.saturating_add(n as u64);
        if last_emit.elapsed() >= std::time::Duration::from_millis(33) {
            *last_emit = std::time::Instant::now();
            on_progress(progress);
        }
    }
    let _ = fs::set_permissions(dst, meta.permissions());
    progress.done_items += 1;
    if last_emit.elapsed() >= std::time::Duration::from_millis(33) {
        *last_emit = std::time::Instant::now();
        on_progress(progress);
    }
    Ok(())
}

fn copy_recursive(src: &Path, dst: &Path) -> Result<()> {
    let mut progress = TransferProgress {
        kind: TransferKind::Copy,
        total_items: 0,
        done_items: 0,
        total_bytes: 0,
        copied_bytes: 0,
        current_name: String::new(),
    };
    let mut last_emit = std::time::Instant::now();
    copy_recursive_with_progress(src, dst, &mut progress, &mut last_emit, &mut |_| {})
}

fn copy_recursive_with_progress<F>(
    src: &Path,
    dst: &Path,
    progress: &mut TransferProgress,
    last_emit: &mut std::time::Instant,
    on_progress: &mut F,
) -> Result<()>
where
    F: FnMut(&TransferProgress),
{
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(src)?;
        std::os::unix::fs::symlink(&target, dst)?;
        progress.done_items += 1;
        return Ok(());
    }

    if meta.is_dir() {
        fs::create_dir_all(dst)?;
        for item in fs::read_dir(src)? {
            let entry = item?;
            let child_dst = dst.join(entry.file_name());
            copy_recursive_with_progress(
                &entry.path(),
                &child_dst,
                progress,
                last_emit,
                on_progress,
            )?;
        }
    } else {
        if let Some(name) = src.file_name().and_then(|n| n.to_str()) {
            progress.current_name = name.to_string();
        }
        copy_file_chunked(src, dst, &meta, progress, last_emit, on_progress)?;
    }
    Ok(())
}

fn delete_permanently_single(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if meta.is_dir() && !meta.file_type().is_symlink() {
        fs::remove_dir_all(path).with_context(|| format!("Failed to delete {}", path.display()))
    } else {
        fs::remove_file(path).with_context(|| format!("Failed to delete {}", path.display()))
    }
}

#[cfg(target_os = "macos")]
fn trash_single(path: &Path) -> Result<Option<PathBuf>> {
    use objc2::rc::Retained;
    use objc2_foundation::{NSFileManager, NSString, NSURL};

    let fm = NSFileManager::defaultManager();
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let ns_path = NSString::from_str(&abs.to_string_lossy());
    let url = NSURL::fileURLWithPath(&ns_path);
    let mut resulting: Option<Retained<NSURL>> = None;
    fm.trashItemAtURL_resultingItemURL_error(&url, Some(&mut resulting))
        .map_err(|e| anyhow!("Failed to move {} to Trash: {:?}", path.display(), e))?;
    let dest = resulting
        .and_then(|u| u.path())
        .map(|s| PathBuf::from(s.to_string()));
    Ok(dest)
}

#[cfg(target_os = "linux")]
fn percent_encode_trash_path(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        let keep = b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn percent_decode_trash_path(raw: &str) -> PathBuf {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            )
        {
            out.push(((hi << 4) | lo) as u8);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    PathBuf::from(OsString::from_vec(out))
}

#[cfg(target_os = "linux")]
fn linux_trashinfo_path_for(trash_file: &Path) -> Option<PathBuf> {
    let name = trash_file.file_name()?.to_str()?;
    Some(
        crate::fs_model::xdg_trash_base_dir()
            .join("info")
            .join(format!("{name}.trashinfo")),
    )
}

#[cfg(target_os = "linux")]
fn remove_linux_trashinfo(trash_file: &Path) {
    if let Some(info_path) = linux_trashinfo_path_for(trash_file) {
        let _ = fs::remove_file(info_path);
    }
}

#[cfg(target_os = "linux")]
fn read_linux_trashinfo_original_path(trash_file: &Path) -> Option<PathBuf> {
    let info_path = linux_trashinfo_path_for(trash_file)?;
    let content = fs::read_to_string(info_path).ok()?;
    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("Path=") {
            let decoded = percent_decode_trash_path(rest.trim());
            if decoded.is_absolute() {
                return Some(decoded);
            }
            return Some(crate::fs_model::xdg_trash_base_dir().join(decoded));
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn format_deletion_date() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as libc::time_t;
    let mut tm = std::mem::MaybeUninit::<libc::tm>::uninit();
    let ptr = unsafe { libc::localtime_r(&secs, tm.as_mut_ptr()) };
    if !ptr.is_null() {
        let tm = unsafe { tm.assume_init() };
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec
        )
    } else {
        "1970-01-01T00:00:00".to_string()
    }
}

#[cfg(target_os = "linux")]
fn trash_single(path: &Path) -> Result<Option<PathBuf>> {
    use std::io::Write;
    use std::os::unix::ffi::OsStrExt;

    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let name = abs
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| anyhow!("Invalid file name: {}", path.display()))?;

    let base = crate::fs_model::xdg_trash_base_dir();
    let files_dir = base.join("files");
    let info_dir = base.join("info");
    fs::create_dir_all(&files_dir)?;
    fs::create_dir_all(&info_dir)?;

    let path_name = Path::new(name);
    let stem = path_name
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name);
    let ext = path_name.extension().and_then(|e| e.to_str());

    let encoded_orig = percent_encode_trash_path(abs.as_os_str().as_bytes());
    let deletion_date = format_deletion_date();
    let trashinfo_body =
        format!("[Trash Info]\nPath={encoded_orig}\nDeletionDate={deletion_date}\n");

    let mut chosen_dest = None;
    let mut chosen_info = None;
    for n in 0..10_000u32 {
        let cand_name = if n == 0 {
            name.to_string()
        } else {
            match ext {
                Some(e) if !e.is_empty() => format!("{stem}.{n}.{e}"),
                _ => format!("{stem}.{n}"),
            }
        };
        let dest = files_dir.join(&cand_name);
        let info = info_dir.join(format!("{cand_name}.trashinfo"));
        if dest.exists() || fs::symlink_metadata(&dest).is_ok() {
            continue;
        }
        if let Ok(mut f) = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&info)
        {
            if f.write_all(trashinfo_body.as_bytes()).is_ok() {
                chosen_dest = Some(dest);
                chosen_info = Some(info);
                break;
            }
            let _ = fs::remove_file(&info);
        }
    }

    let (dest, info) = match (chosen_dest, chosen_info) {
        (Some(d), Some(i)) => (d, i),
        _ => {
            return Err(anyhow!(
                "Failed to allocate Trash entry for {}",
                path.display()
            ));
        }
    };

    if fs::rename(&abs, &dest).is_err() {
        if let Err(err) = copy_recursive(&abs, &dest).and_then(|()| delete_permanently_single(&abs))
        {
            let _ = fs::remove_file(&info);
            return Err(err).with_context(|| format!("Failed to move {} to Trash", path.display()));
        }
    }

    Ok(Some(dest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfer_batch_reports_conflict_and_respects_resolution() {
        let root = std::env::temp_dir().join(format!("files_gpui_batch_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dst = root.join("dst");
        fs::create_dir_all(&dst).unwrap();

        let src_file = root.join("doc.txt");
        let dst_file = dst.join("doc.txt");
        fs::write(&src_file, b"new").unwrap();
        fs::write(&dst_file, b"old").unwrap();

        let mut batch = TransferBatch {
            kind: TransferKind::Move,
            remaining_sources: vec![src_file.clone()],
            dest_dir: dst.clone(),
            apply_all: None,
            affected: Vec::new(),
            moved_pairs: Vec::new(),
            clear_clipboard_on_finish: false,
            tab_id: 1,
        };

        let step = batch.advance(None).unwrap();
        assert!(matches!(step, TransferStep::Conflict { .. }));

        let done = batch.advance(Some(ConflictAction::Replace)).unwrap();
        assert!(matches!(done, TransferStep::Completed));
        assert!(!src_file.exists());
        assert_eq!(fs::read(&dst_file).unwrap(), b"new");

        // Same-folder copy automatically duplicates without triggering a conflict.
        let mut same_dir_copy = TransferBatch {
            kind: TransferKind::Copy,
            remaining_sources: vec![dst_file.clone()],
            dest_dir: dst.clone(),
            apply_all: None,
            affected: Vec::new(),
            moved_pairs: Vec::new(),
            clear_clipboard_on_finish: false,
            tab_id: 1,
        };
        let duplicated = same_dir_copy.advance(None).unwrap();
        assert!(matches!(duplicated, TransferStep::Completed));
        assert_eq!(fs::read(&dst_file).unwrap(), b"new");
        assert_eq!(fs::read(dst.join("doc (1).txt")).unwrap(), b"new");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn unique_destination_avoids_collisions() {
        let dir = std::env::temp_dir().join(format!("files_gpui_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("notes.txt"), b"hi").unwrap();

        let dup = unique_destination(&dir, "notes.txt", true);
        assert_eq!(
            dup.file_name().unwrap().to_str().unwrap(),
            "notes (copy).txt"
        );

        let plain = unique_destination(&dir, "notes.txt", false);
        assert_eq!(
            plain.file_name().unwrap().to_str().unwrap(),
            "notes (1).txt"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn move_items_moves_into_destination_folder() {
        let root =
            std::env::temp_dir().join(format!("files_gpui_move_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let sub = root.join("target_dir");
        fs::create_dir_all(&sub).unwrap();
        let file_a = root.join("a.txt");
        fs::write(&file_a, b"hello").unwrap();

        let moved = move_items(std::slice::from_ref(&file_a), &sub).unwrap();
        assert_eq!(moved.len(), 1);
        assert!(!file_a.exists());
        assert!(sub.join("a.txt").exists());

        // Moving another file with the same name must not overwrite existing a.txt
        let file_a2 = root.join("a.txt");
        fs::write(&file_a2, b"second").unwrap();
        let moved2 = move_items(std::slice::from_ref(&file_a2), &sub).unwrap();
        assert_eq!(moved2.len(), 1);
        assert_eq!(fs::read(sub.join("a.txt")).unwrap(), b"hello");
        assert_eq!(fs::read(sub.join("a (1).txt")).unwrap(), b"second");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn protected_system_paths_blocked_while_user_files_allowed() {
        let mac_home = Path::new("/Users/alice");
        assert!(is_protected_for_home(Path::new("/"), mac_home));
        assert!(is_protected_for_home(Path::new("/System"), mac_home));
        assert!(is_protected_for_home(
            Path::new("/system/Library"),
            mac_home
        ));
        assert!(is_protected_for_home(Path::new("/Applications"), mac_home));
        assert!(is_protected_for_home(Path::new("/Users"), mac_home));
        assert!(is_protected_for_home(Path::new("/Users/alice"), mac_home));
        assert!(is_protected_for_home(Path::new("/etc"), mac_home));
        assert!(is_protected_for_home(Path::new("/Volumes"), mac_home));
        assert!(!is_protected_for_home(
            Path::new("/Users/alice/Documents/test.txt"),
            mac_home
        ));
        assert!(!is_protected_for_home(
            Path::new("/Applications/Files.app"),
            mac_home
        ));
        assert!(!is_protected_for_home(
            Path::new("/tmp/my_scratch"),
            mac_home
        ));

        let linux_home = Path::new("/home/alice");
        assert!(is_protected_for_home(Path::new("/home"), linux_home));
        assert!(is_protected_for_home(Path::new("/home/alice"), linux_home));
        assert!(is_protected_for_home(Path::new("/boot"), linux_home));
        assert!(is_protected_for_home(Path::new("/proc/self"), linux_home));
        assert!(is_protected_for_home(Path::new("/sys/class"), linux_home));
        assert!(!is_protected_for_home(
            Path::new("/home/alice/Documents/notes.txt"),
            linux_home
        ));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_trash_path_percent_encoding_roundtrips() {
        use std::os::unix::ffi::OsStrExt;
        let orig = Path::new("/home/alice/Documentos/Relatório Final (100%).pdf");
        let encoded = percent_encode_trash_path(orig.as_os_str().as_bytes());
        assert!(encoded.contains("%20"));
        assert!(encoded.contains("%25"));
        let decoded = percent_decode_trash_path(&encoded);
        assert_eq!(decoded, orig);
    }

    #[test]
    fn undo_op_reverses_and_redoes_create_rename_and_move() {
        let root =
            std::env::temp_dir().join(format!("files_gpui_undo_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();

        let folder = create_folder(&root, "alpha").unwrap();
        assert!(folder.is_dir());
        let mut op_create = UndoOp::CreateFolder {
            path: folder.clone(),
        };
        op_create.undo().unwrap();
        assert!(!folder.exists());
        op_create.redo().unwrap();
        assert!(folder.is_dir());

        let renamed = rename_item(&folder, "beta").unwrap();
        assert!(renamed.is_dir());
        assert!(!folder.exists());
        let mut op_rename = UndoOp::Rename {
            from: folder.clone(),
            to: renamed.clone(),
        };
        op_rename.undo().unwrap();
        assert!(folder.is_dir());
        assert!(!renamed.exists());
        op_rename.redo().unwrap();
        assert!(renamed.is_dir());

        let dest_dir = create_folder(&root, "dest").unwrap();
        let file = create_empty_document(&root, "doc.txt").unwrap();
        let moved_file = dest_dir.join("doc.txt");
        let mut batch = TransferBatch {
            kind: TransferKind::Move,
            remaining_sources: vec![file.clone()],
            dest_dir: dest_dir.clone(),
            apply_all: None,
            affected: Vec::new(),
            moved_pairs: Vec::new(),
            clear_clipboard_on_finish: false,
            tab_id: 1,
        };
        assert!(matches!(
            batch.advance(None).unwrap(),
            TransferStep::Completed
        ));
        assert!(!file.exists());
        assert!(moved_file.exists());

        let mut op_move = UndoOp::Move {
            pairs: batch.moved_pairs,
        };
        op_move.undo().unwrap();
        assert!(file.exists());
        assert!(!moved_file.exists());
        op_move.redo().unwrap();
        assert!(!file.exists());
        assert!(moved_file.exists());

        let _ = fs::remove_dir_all(&root);
    }
}
