use gpui::{Hsla, SharedString, WindowAppearance, rgb};

use crate::config::ColorScheme;

#[derive(Debug, Clone)]
pub struct AdwaitaTheme {
    pub is_dark: bool,
    pub window_bg: Hsla,
    pub view_bg: Hsla,
    pub sidebar_bg: Hsla,
    pub headerbar_bg: Hsla,
    pub card_bg: Hsla,
    pub elevated_bg: Hsla,
    pub hover_bg: Hsla,
    pub active_bg: Hsla,
    pub selection_bg: Hsla,
    pub selection_border: Hsla,
    pub border: Hsla,
    pub subtle_border: Hsla,
    pub text: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    pub accent: Hsla,
    pub accent_fg: Hsla,
    pub accent_hex: Option<String>,
    #[allow(dead_code)]
    pub folder_color: Hsla,
    pub star_color: Hsla,
    pub danger: Hsla,
    #[allow(dead_code)]
    pub success: Hsla,
    pub warning: Hsla,
}

fn mix_rgb(base: (u8, u8, u8), target: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let blend = |a: u8, b: u8| -> u8 {
        ((f32::from(a) * (1.0 - t) + f32::from(b) * t).clamp(0.0, 255.0)).round() as u8
    };
    (
        blend(base.0, target.0),
        blend(base.1, target.1),
        blend(base.2, target.2),
    )
}

fn rgb_u32(c: (u8, u8, u8)) -> u32 {
    (u32::from(c.0) << 16) | (u32::from(c.1) << 8) | u32::from(c.2)
}

fn perceived_luma(c: (u8, u8, u8)) -> f32 {
    (0.299 * f32::from(c.0) + 0.587 * f32::from(c.1) + 0.114 * f32::from(c.2)) / 255.0
}

#[cfg(target_os = "macos")]
fn system_accent_rgb(is_dark: bool) -> Option<(u8, u8, u8)> {
    use std::cell::Cell;
    use std::rc::Rc;

    use block2::RcBlock;
    use objc2_app_kit::{
        NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSColor, NSColorSpace,
    };

    let name = unsafe {
        if is_dark {
            NSAppearanceNameDarkAqua
        } else {
            NSAppearanceNameAqua
        }
    };
    let result = Rc::new(Cell::new(None));
    let read_color = {
        let result = result.clone();
        move || {
            let accent = NSColor::controlAccentColor();
            let srgb = NSColorSpace::sRGBColorSpace();
            if let Some(rgb_color) = accent.colorUsingColorSpace(&srgb) {
                let r = (rgb_color.redComponent().clamp(0.0, 1.0) * 255.0).round() as u8;
                let g = (rgb_color.greenComponent().clamp(0.0, 1.0) * 255.0).round() as u8;
                let b = (rgb_color.blueComponent().clamp(0.0, 1.0) * 255.0).round() as u8;
                result.set(Some((r, g, b)));
            }
        }
    };

    if let Some(appearance) = NSAppearance::appearanceNamed(name) {
        let block = RcBlock::new(move || {
            read_color();
        });
        appearance.performAsCurrentDrawingAppearance(&block);
    } else {
        read_color();
    }

    result.get()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemAppearanceEvent {
    AccentColorChanged,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    TextScaleChanged,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    IconThemeChanged,
}

#[cfg(target_os = "linux")]
static ACCENT_RGB_CACHE: parking_lot::RwLock<Option<Option<(u8, u8, u8)>>> =
    parking_lot::RwLock::new(None);

#[cfg(target_os = "linux")]
static INITIAL_TEXT_SCALE: std::sync::OnceLock<f32> = std::sync::OnceLock::new();

#[cfg(target_os = "linux")]
static TEXT_SCALE_CACHE: parking_lot::RwLock<Option<f32>> = parking_lot::RwLock::new(None);

#[cfg(target_os = "linux")]
fn parse_text_scale_factor(raw: &str) -> Option<f32> {
    let val: f64 = raw.trim().parse().ok()?;
    if !val.is_finite() || val <= 0.0 {
        return None;
    }
    Some((val as f32).clamp(0.5, 3.0))
}

#[cfg(target_os = "linux")]
fn query_system_text_scale_factor() -> Option<f32> {
    let out = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "text-scaling-factor"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    parse_text_scale_factor(&raw)
}

#[cfg(target_os = "linux")]
pub fn initial_text_scale_factor() -> f32 {
    *INITIAL_TEXT_SCALE.get_or_init(|| query_system_text_scale_factor().unwrap_or(1.0))
}

#[cfg(target_os = "linux")]
pub fn current_system_text_scale_factor() -> f32 {
    if let Some(cached) = *TEXT_SCALE_CACHE.read() {
        return cached;
    }
    let scale = initial_text_scale_factor();
    *TEXT_SCALE_CACHE.write() = Some(scale);
    scale
}

#[cfg(target_os = "linux")]
pub fn set_cached_text_scale_factor(scale: f32) {
    if scale.is_finite() && scale > 0.0 {
        *TEXT_SCALE_CACHE.write() = Some(scale.clamp(0.5, 3.0));
    }
}

#[cfg(target_os = "linux")]
fn query_system_accent_rgb() -> Option<(u8, u8, u8)> {
    let out = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "accent-color"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let name = raw.trim().trim_matches('\'').trim_matches('"');
    match name {
        "blue" => Some((0x35, 0x84, 0xe4)),
        "teal" => Some((0x21, 0x90, 0xa4)),
        "green" => Some((0x3a, 0x94, 0x4a)),
        "yellow" => Some((0xc8, 0x88, 0x00)),
        "orange" => Some((0xed, 0x5b, 0x00)),
        "red" => Some((0xe6, 0x2d, 0x42)),
        "pink" => Some((0xd5, 0x61, 0x99)),
        "purple" => Some((0x91, 0x41, 0xac)),
        "slate" => Some((0x6f, 0x83, 0x96)),
        _ => None,
    }
}

#[cfg(target_os = "linux")]
fn system_accent_rgb(_is_dark: bool) -> Option<(u8, u8, u8)> {
    if let Some(cached) = *ACCENT_RGB_CACHE.read() {
        return cached;
    }
    let queried = query_system_accent_rgb();
    *ACCENT_RGB_CACHE.write() = Some(queried);
    queried
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn system_accent_rgb(_is_dark: bool) -> Option<(u8, u8, u8)> {
    None
}

#[cfg(target_os = "macos")]
pub fn observe_system_colors(tx: async_channel::Sender<SystemAppearanceEvent>) {
    use std::ptr::NonNull;

    use block2::RcBlock;
    use objc2_app_kit::NSSystemColorsDidChangeNotification;
    use objc2_foundation::{NSNotification, NSNotificationCenter, NSOperationQueue};

    let center = NSNotificationCenter::defaultCenter();
    let main_queue = NSOperationQueue::mainQueue();
    let block = RcBlock::new(move |_: NonNull<NSNotification>| {
        let _ = tx.try_send(SystemAppearanceEvent::AccentColorChanged);
    });
    let name = unsafe { NSSystemColorsDidChangeNotification };
    let observer = unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(name),
            None,
            Some(&main_queue),
            &block,
        )
    };
    std::mem::forget(observer);
}

#[cfg(target_os = "linux")]
pub fn observe_system_colors(tx: async_channel::Sender<SystemAppearanceEvent>) {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};

    // Capture the baseline Xft.dpi / text-scaling-factor before any live changes happen.
    let _ = initial_text_scale_factor();

    std::thread::spawn(move || {
        let Ok(mut child) = Command::new("gsettings")
            .args(["monitor", "org.gnome.desktop.interface"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        else {
            return;
        };
        let Some(stdout) = child.stdout.take() else {
            return;
        };
        let reader = BufReader::new(stdout);
        for line in reader.lines() {
            let Ok(line) = line else {
                break;
            };
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("text-scaling-factor:") {
                if let Some(scale) = parse_text_scale_factor(rest) {
                    set_cached_text_scale_factor(scale);
                    if tx
                        .try_send(SystemAppearanceEvent::TextScaleChanged)
                        .is_err()
                    {
                        break;
                    }
                }
            } else if trimmed.starts_with("accent-color:") {
                *ACCENT_RGB_CACHE.write() = Some(query_system_accent_rgb());
                if tx
                    .try_send(SystemAppearanceEvent::AccentColorChanged)
                    .is_err()
                {
                    break;
                }
            } else if trimmed.starts_with("icon-theme:") {
                crate::system_icons::invalidate_linux_icon_theme_cache();
                if tx
                    .try_send(SystemAppearanceEvent::IconThemeChanged)
                    .is_err()
                {
                    break;
                }
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    });
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn observe_system_colors(_tx: async_channel::Sender<SystemAppearanceEvent>) {}

impl AdwaitaTheme {
    pub fn themed_icon_path(&self, raw_path: &'static str) -> SharedString {
        self.themed_icon_path_with_color(raw_path, None)
    }

    pub fn themed_icon_path_with_color(
        &self,
        raw_path: &'static str,
        custom_hex: Option<&str>,
    ) -> SharedString {
        if raw_path.starts_with("adwaita/places/") && raw_path != "adwaita/places/user-trash.svg" {
            if let Some(hex) =
                custom_hex.filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return SharedString::from(format!("themed/{hex}/{raw_path}"));
            }
            if let Some(hex) = &self.accent_hex {
                return SharedString::from(format!("themed/{hex}/{raw_path}"));
            }
        }
        SharedString::from(raw_path)
    }

    pub fn light() -> Self {
        let custom = system_accent_rgb(false);
        let accent_tuple = custom.unwrap_or((0x35, 0x84, 0xe4));
        let accent_u32 = rgb_u32(accent_tuple);
        let accent_fg = if perceived_luma(accent_tuple) > 0.68 {
            rgb(0x1e1e22).into()
        } else {
            rgb(0xffffff).into()
        };
        let accent_hex = custom.map(|(r, g, b)| format!("{r:02x}{g:02x}{b:02x}"));

        Self {
            is_dark: false,
            window_bg: rgb(0xfafafb).into(),
            view_bg: rgb(0xffffff).into(),
            #[cfg(target_os = "macos")]
            sidebar_bg: Hsla::from(rgb(0xf2f2f4)).opacity(0.86),
            #[cfg(not(target_os = "macos"))]
            sidebar_bg: rgb(0xf2f2f4).into(),
            headerbar_bg: rgb(0xf3f3f5).into(),
            card_bg: rgb(0xf6f6f7).into(),
            elevated_bg: rgb(0xffffff).into(),
            hover_bg: Hsla::from(rgb(0x000000)).opacity(0.055),
            active_bg: Hsla::from(rgb(0x000000)).opacity(0.095),
            selection_bg: Hsla::from(rgb(accent_u32)).opacity(0.16),
            selection_border: Hsla::from(rgb(accent_u32)).opacity(0.65),
            border: Hsla::from(rgb(0x000000)).opacity(0.11),
            subtle_border: Hsla::from(rgb(0x000000)).opacity(0.06),
            text: rgb(0x2e2e32).into(),
            text_secondary: rgb(0x5e5c64).into(),
            text_muted: rgb(0x8e8d92).into(),
            accent: rgb(accent_u32).into(),
            accent_fg,
            accent_hex,
            folder_color: rgb(accent_u32).into(),
            star_color: rgb(0xe5a50a).into(),
            danger: rgb(0xe01b24).into(),
            success: rgb(0x2ec27e).into(),
            warning: rgb(0xe5a50a).into(),
        }
    }

    pub fn dark() -> Self {
        let custom = system_accent_rgb(true);
        let accent_tuple = custom.unwrap_or((0x35, 0x84, 0xe4));
        let accent_u32 = rgb_u32(accent_tuple);
        let light_accent = custom
            .map(|c| rgb_u32(mix_rgb(c, (255, 255, 255), 0.22)))
            .unwrap_or(0x62a0ea);
        let accent_fg = if perceived_luma(accent_tuple) > 0.68 {
            rgb(0x1e1e22).into()
        } else {
            rgb(0xffffff).into()
        };
        let accent_hex = custom.map(|(r, g, b)| format!("{r:02x}{g:02x}{b:02x}"));

        Self {
            is_dark: true,
            window_bg: rgb(0x222226).into(),
            view_bg: rgb(0x1e1e22).into(),
            #[cfg(target_os = "macos")]
            sidebar_bg: Hsla::from(rgb(0x28282c)).opacity(0.78),
            #[cfg(not(target_os = "macos"))]
            sidebar_bg: rgb(0x28282c).into(),
            headerbar_bg: rgb(0x28282d).into(),
            card_bg: rgb(0x303036).into(),
            elevated_bg: rgb(0x36363d).into(),
            hover_bg: Hsla::from(rgb(0xffffff)).opacity(0.07),
            active_bg: Hsla::from(rgb(0xffffff)).opacity(0.12),
            selection_bg: Hsla::from(rgb(accent_u32)).opacity(0.28),
            selection_border: Hsla::from(rgb(light_accent)).opacity(0.75),
            border: Hsla::from(rgb(0xffffff)).opacity(0.11),
            subtle_border: Hsla::from(rgb(0xffffff)).opacity(0.06),
            text: rgb(0xf3f3f5).into(),
            text_secondary: rgb(0xbcbcc4).into(),
            text_muted: rgb(0x84848c).into(),
            accent: rgb(accent_u32).into(),
            accent_fg,
            accent_hex,
            folder_color: rgb(light_accent).into(),
            star_color: rgb(0xf6d32d).into(),
            danger: rgb(0xf66151).into(),
            success: rgb(0x33d17a).into(),
            warning: rgb(0xf5c211).into(),
        }
    }

    pub fn for_appearance(scheme: ColorScheme, appearance: WindowAppearance) -> Self {
        let system_dark = matches!(
            appearance,
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        let dark = match scheme {
            ColorScheme::System => system_dark,
            ColorScheme::Light => false,
            ColorScheme::Dark => true,
        };
        if dark { Self::dark() } else { Self::light() }
    }
}

/// Returns an opaque sidebar color in macOS fullscreen so `WindowBackgroundAppearance::Blurred`
/// does not blend a translucent sidebar against the black fullscreen Space backdrop.
pub(crate) fn effective_sidebar_bg(mut bg: Hsla, is_fullscreen: bool) -> Hsla {
    if cfg!(target_os = "macos") && is_fullscreen {
        bg.a = 1.0;
    }
    bg
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themed_icon_path_leaves_trash_and_non_places_untouched() {
        let mut theme = AdwaitaTheme::light();
        theme.accent_hex = Some("af52de".to_string());

        assert_eq!(
            theme.themed_icon_path("adwaita/places/folder.svg").as_ref(),
            "themed/af52de/adwaita/places/folder.svg"
        );
        assert_eq!(
            theme
                .themed_icon_path("adwaita/places/user-trash.svg")
                .as_ref(),
            "adwaita/places/user-trash.svg"
        );
        assert_eq!(
            theme
                .themed_icon_path("adwaita/mimetypes/text-x-generic.svg")
                .as_ref(),
            "adwaita/mimetypes/text-x-generic.svg"
        );
        assert_eq!(
            theme
                .themed_icon_path_with_color("adwaita/places/folder.svg", Some("2ec27e"))
                .as_ref(),
            "themed/2ec27e/adwaita/places/folder.svg"
        );
        assert_eq!(
            theme
                .themed_icon_path_with_color("adwaita/places/user-trash.svg", Some("2ec27e"))
                .as_ref(),
            "adwaita/places/user-trash.svg"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn text_scale_factor_parsing_validates_and_clamps() {
        assert_eq!(parse_text_scale_factor("1.0\n"), Some(1.0));
        assert_eq!(parse_text_scale_factor(" 1.25 "), Some(1.25));
        assert_eq!(parse_text_scale_factor("0.1"), Some(0.5));
        assert_eq!(parse_text_scale_factor("8.0"), Some(3.0));
        assert_eq!(parse_text_scale_factor("0.0"), None);
        assert_eq!(parse_text_scale_factor("-1.5"), None);
        assert_eq!(parse_text_scale_factor("NaN"), None);
        assert_eq!(parse_text_scale_factor("abc"), None);
    }

    #[test]
    fn effective_sidebar_bg_becomes_opaque_in_macos_fullscreen() {
        let light = AdwaitaTheme::light();
        let fullscreen_bg = effective_sidebar_bg(light.sidebar_bg, true);
        let windowed_bg = effective_sidebar_bg(light.sidebar_bg, false);
        assert_eq!(windowed_bg.a, light.sidebar_bg.a);
        if cfg!(target_os = "macos") {
            assert_eq!(fullscreen_bg.a, 1.0);
        } else {
            assert_eq!(fullscreen_bg.a, light.sidebar_bg.a);
        }
    }
}
