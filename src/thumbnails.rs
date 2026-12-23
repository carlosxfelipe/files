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
    #[cfg(target_os = "macos")]
    if let Some(ql_png) = try_qlmanage(video_path, tmp_dir) {
        return Some(ql_png);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = tmp_dir;
    #[cfg(target_os = "linux")]
    if let Some(ft_png) = try_ffmpegthumbnailer(video_path, tmp_out) {
        return Some(ft_png);
    }
    try_ffmpeg(video_path, tmp_out)
}

#[cfg(target_os = "macos")]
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

#[cfg(target_os = "linux")]
fn try_ffmpegthumbnailer(video_path: &Path, out_png: &Path) -> Option<PathBuf> {
    let ok = Command::new("ffmpegthumbnailer")
        .arg("-i")
        .arg(video_path)
        .arg("-o")
        .arg(out_png)
        .arg("-s")
        .arg("256")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if ok && fs::metadata(out_png).is_ok_and(|m| m.len() > 0) {
        Some(out_png.to_path_buf())
    } else {
        None
    }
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

#[cfg(target_os = "macos")]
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

#[cfg(not(target_os = "macos"))]
pub fn app_icon_key(_entry: &FileEntry) -> Option<VideoThumbKey> {
    None
}

#[cfg(target_os = "macos")]
pub fn finder_folder_icon_key(entry: &FileEntry) -> Option<VideoThumbKey> {
    if !entry.is_dir
        || entry
            .path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("app"))
    {
        return None;
    }
    let icon_r = entry.path.join("Icon\r");
    let meta = fs::metadata(&icon_r).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    Some((
        entry.path.clone(),
        meta.len().saturating_add(2),
        mtime_nanos,
    ))
}

#[cfg(not(target_os = "macos"))]
pub fn finder_folder_icon_key(_entry: &FileEntry) -> Option<VideoThumbKey> {
    None
}

pub fn is_supported_custom_icon_image(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| {
                #[cfg(target_os = "macos")]
                {
                    matches!(
                        ext.to_ascii_lowercase().as_str(),
                        "png"
                            | "jpg"
                            | "jpeg"
                            | "gif"
                            | "webp"
                            | "bmp"
                            | "ico"
                            | "icns"
                            | "svg"
                            | "tiff"
                            | "tif"
                            | "heic"
                    )
                }
                #[cfg(not(target_os = "macos"))]
                {
                    matches!(
                        ext.to_ascii_lowercase().as_str(),
                        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "svg"
                    )
                }
            })
}

pub fn needs_raster_cache(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            #[cfg(target_os = "macos")]
            {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "icns" | "svg" | "tiff" | "tif" | "heic"
                )
            }
            #[cfg(not(target_os = "macos"))]
            {
                ext.eq_ignore_ascii_case("svg")
            }
        })
}

pub fn custom_image_thumb_key(path: &Path) -> Option<VideoThumbKey> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    Some((path.to_path_buf(), meta.len() ^ 0x4943_4f50, mtime_nanos))
}

#[cfg(target_os = "macos")]
pub(crate) fn save_ns_image_as_png(
    icon: &objc2_app_kit::NSImage,
    out_png: &Path,
) -> Option<PathBuf> {
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
    use objc2_foundation::{NSDictionary, NSSize};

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
    fs::write(out_png, bytes).ok()?;
    Some(out_png.to_path_buf())
}

#[cfg(target_os = "macos")]
pub fn generate_app_icon_thumbnail(key: &VideoThumbKey) -> Option<PathBuf> {
    if let Some(existing) = existing_cached_thumbnail(key) {
        return Some(existing);
    }
    let cache_root = thumbs_cache_dir();
    fs::create_dir_all(&cache_root).ok()?;
    let out_png = cached_video_thumbnail_path(key);

    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::NSString;

    let ws = NSWorkspace::sharedWorkspace();
    let ns_path = NSString::from_str(&key.0.to_string_lossy());
    let icon = ws.iconForFile(&ns_path);
    save_ns_image_as_png(&icon, &out_png)
}

#[cfg(not(target_os = "macos"))]
pub fn generate_app_icon_thumbnail(_key: &VideoThumbKey) -> Option<PathBuf> {
    None
}

pub(crate) fn render_svg_to_png(svg_path: &Path, out_png: &Path) -> Option<PathBuf> {
    let svg_bytes = fs::read(svg_path).ok()?;
    let mut opts = resvg::usvg::Options::default();
    opts.resources_dir = svg_path.parent().map(Path::to_path_buf);
    let tree = resvg::usvg::Tree::from_data(&svg_bytes, &opts).ok()?;
    let size = tree.size();
    let (w, h) = (size.width(), size.height());
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    const TARGET: u32 = 256;
    let target_f = TARGET as f32;
    let scale = (target_f / w).min(target_f / h);
    let dx = (target_f - w * scale) * 0.5;
    let dy = (target_f - h * scale) * 0.5;
    let transform = resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy);
    let mut pixmap = resvg::tiny_skia::Pixmap::new(TARGET, TARGET)?;
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    pixmap.save_png(out_png).ok()?;
    Some(out_png.to_path_buf())
}

pub fn generate_custom_image_thumbnail(key: &VideoThumbKey) -> Option<PathBuf> {
    if let Some(existing) = existing_cached_thumbnail(key) {
        return Some(existing);
    }
    let cache_root = thumbs_cache_dir();
    fs::create_dir_all(&cache_root).ok()?;
    let out_png = cached_video_thumbnail_path(key);

    if key
        .0
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
    {
        return render_svg_to_png(&key.0, &out_png);
    }

    #[cfg(target_os = "macos")]
    {
        use objc2::AnyThread;
        use objc2_app_kit::NSImage;
        use objc2_foundation::NSString;

        let ns_path = NSString::from_str(&key.0.to_string_lossy());
        let image = NSImage::initWithContentsOfFile(NSImage::alloc(), &ns_path)?;
        save_ns_image_as_png(&image, &out_png)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = out_png;
        None
    }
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

    #[test]
    fn svg_custom_icon_renders_centered_with_transparent_background() {
        let dir = std::env::temp_dir().join(format!("files_svg_icon_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let svg_path = dir.join("small.svg");
        let out_png = dir.join("out.png");
        // Small 24x24 SVG with centered circle leaving corners transparent
        fs::write(
            &svg_path,
            br##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><circle cx="12" cy="12" r="8" fill="#2ec27e"/></svg>"##,
        )
        .unwrap();

        let produced = render_svg_to_png(&svg_path, &out_png).expect("render svg");
        let png_bytes = fs::read(&produced).unwrap();
        let pixmap = resvg::tiny_skia::Pixmap::decode_png(&png_bytes).expect("decode png");
        assert_eq!(pixmap.width(), 256);
        assert_eq!(pixmap.height(), 256);
        let corner = pixmap.pixel(0, 0).unwrap();
        assert_eq!(corner.alpha(), 0);
        let center = pixmap.pixel(128, 128).unwrap();
        assert_eq!(center.alpha(), 255);
        assert!(center.green() > center.red());

        let _ = fs::remove_dir_all(&dir);
    }
}
