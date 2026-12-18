use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use crate::config::cache_dir;
use crate::fs_model::{FileCategory, FileEntry};

pub type VideoThumbKey = (PathBuf, u64, u64);

pub fn video_thumb_key(entry: &FileEntry) -> Option<VideoThumbKey> {
    if entry.is_dir || entry.category != FileCategory::Video || entry.size == 0 {
        return None;
    }
    let mtime_nanos = entry
        .modified
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    Some((entry.path.clone(), entry.size, mtime_nanos))
}

fn fnv1a_key(key: &VideoThumbKey) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x100000001b3);
    };
    feed(key.0.to_string_lossy().as_bytes());
    feed(&key.1.to_le_bytes());
    feed(&key.2.to_le_bytes());
    hash
}

pub fn thumbs_cache_dir() -> PathBuf {
    cache_dir().join("video-thumbs")
}

pub fn cached_video_thumbnail_path(key: &VideoThumbKey) -> PathBuf {
    thumbs_cache_dir().join(format!("{:016x}.png", fnv1a_key(key)))
}

pub fn existing_cached_thumbnail(key: &VideoThumbKey) -> Option<PathBuf> {
    let path = cached_video_thumbnail_path(key);
    let meta = fs::metadata(&path).ok()?;
    if meta.is_file() && meta.len() > 0 {
        Some(path)
    } else {
        None
    }
}

pub fn generate_video_thumbnail(key: &VideoThumbKey) -> Option<PathBuf> {
    if let Some(existing) = existing_cached_thumbnail(key) {
        return Some(existing);
    }

    let video_path = &key.0;
    if !video_path.is_file() {
        return None;
    }

    let cache_root = thumbs_cache_dir();
    fs::create_dir_all(&cache_root).ok()?;

    let hash = fnv1a_key(key);
    let tmp_dir = cache_root.join(format!(".tmp-{:016x}-{}", hash, std::process::id()));
    let _ = fs::remove_dir_all(&tmp_dir);
    fs::create_dir_all(&tmp_dir).ok()?;

    let tmp_out = tmp_dir.join("thumb.png");
    let generated = generate_into_temp(video_path, &tmp_dir, &tmp_out);
    let final_path = cached_video_thumbnail_path(key);

    let result = if let Some(src_png) = generated
        && fs::metadata(&src_png).is_ok_and(|m| m.is_file() && m.len() > 0)
    {
        if fs::rename(&src_png, &final_path).is_ok() {
            Some(final_path)
        } else if fs::copy(&src_png, &final_path).is_ok() {
            Some(final_path)
        } else {
            None
        }
    } else {
        None
    };

    let _ = fs::remove_dir_all(&tmp_dir);
    result
}

fn generate_into_temp(video_path: &Path, tmp_dir: &Path, tmp_out: &Path) -> Option<PathBuf> {
    if let Some(ql_png) = try_qlmanage(video_path, tmp_dir) {
        return Some(ql_png);
    }
    try_ffmpeg(video_path, tmp_out)
}

fn try_qlmanage(video_path: &Path, tmp_dir: &Path) -> Option<PathBuf> {
    let status = Command::new("/usr/bin/qlmanage")
        .arg("-t")
        .arg("-s")
        .arg("256")
        .arg("-o")
        .arg(tmp_dir)
        .arg(video_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()?;

    if !status.success() {
        return None;
    }

    if let Some(name) = video_path.file_name().and_then(|n| n.to_str()) {
        let candidate = tmp_dir.join(format!("{name}.png"));
        if fs::metadata(&candidate).is_ok_and(|m| m.len() > 0) {
            return Some(candidate);
        }
    }

    let entries = fs::read_dir(tmp_dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"))
            && fs::metadata(&p).is_ok_and(|m| m.len() > 0)
        {
            return Some(p);
        }
    }
    None
}

fn find_ffmpeg() -> Option<PathBuf> {
    for candidate in [
        "/opt/homebrew/bin/ffmpeg",
        "/usr/local/bin/ffmpeg",
        "/usr/bin/ffmpeg",
    ] {
        let p = Path::new(candidate);
        if p.is_file() {
            return Some(p.to_path_buf());
        }
    }
    Some(PathBuf::from("ffmpeg"))
}

fn try_ffmpeg(video_path: &Path, out_png: &Path) -> Option<PathBuf> {
    let bin = find_ffmpeg()?;
    for seek in ["00:00:01", "00:00:00"] {
        let ok = Command::new(&bin)
            .arg("-y")
            .arg("-v")
            .arg("error")
            .arg("-ss")
            .arg(seek)
            .arg("-i")
            .arg(video_path)
            .arg("-frames:v")
            .arg("1")
            .arg("-vf")
            .arg("scale=256:-1:force_original_aspect_ratio=decrease")
            .arg(out_png)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());

        if ok && fs::metadata(out_png).is_ok_and(|m| m.len() > 0) {
            return Some(out_png.to_path_buf());
        }
    }
    None
}

pub fn app_icon_key(entry: &FileEntry) -> Option<VideoThumbKey> {
    if !entry.is_dir
        || !entry
            .path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("app"))
    {
        return None;
    }
    let mtime_nanos = entry
        .modified
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    Some((entry.path.clone(), 1, mtime_nanos))
}

pub fn generate_app_icon_thumbnail(key: &VideoThumbKey) -> Option<PathBuf> {
    if let Some(existing) = existing_cached_thumbnail(key) {
        return Some(existing);
    }
    let cache_root = thumbs_cache_dir();
    fs::create_dir_all(&cache_root).ok()?;
    let out_png = cached_video_thumbnail_path(key);

    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
    use objc2_foundation::{NSDictionary, NSSize, NSString};

    let ws = NSWorkspace::sharedWorkspace();
    let ns_path = NSString::from_str(&key.0.to_string_lossy());
    let icon = ws.iconForFile(&ns_path);
    icon.setSize(NSSize::new(128.0, 128.0));

    let tiff = icon.TIFFRepresentation()?;
    let rep = NSBitmapImageRep::imageRepWithData(&tiff)?;
    let empty_props = NSDictionary::new();
    let png_data = unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &empty_props)?
    };
    let bytes = unsafe { png_data.as_bytes_unchecked() };
    if bytes.is_empty() {
        return None;
    }
    fs::write(&out_png, bytes).ok()?;
    Some(out_png)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_thumb_cache_path_changes_with_metadata() {
        let k1 = (PathBuf::from("/tmp/video.mp4"), 1024, 100);
        let k2 = (PathBuf::from("/tmp/video.mp4"), 2048, 100);
        assert_ne!(
            cached_video_thumbnail_path(&k1),
            cached_video_thumbnail_path(&k2)
        );
    }
}
