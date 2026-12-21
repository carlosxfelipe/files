use std::cell::RefCell;
use std::time::Instant;

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSBackingStoreType, NSColor, NSFont, NSLayoutAttribute, NSProgressIndicator,
    NSProgressIndicatorStyle, NSStackView, NSTextField, NSUserInterfaceLayoutOrientation, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use crate::config::ColorScheme;
use crate::fs_model::format_size;
use crate::fs_ops::{TransferKind, TransferProgress};
use crate::i18n::tr;

struct NativeProgressWindow {
    window: Retained<NSWindow>,
    title_label: Retained<NSTextField>,
    detail_label: Retained<NSTextField>,
    bar: Retained<NSProgressIndicator>,
    started_at: Instant,
    shown: bool,
    active: bool,
}

thread_local! {
    static PROGRESS_WIN: RefCell<Option<NativeProgressWindow>> = const { RefCell::new(None) };
}

fn apply_window_appearance(window: &NSWindow, scheme: ColorScheme) {
    let appearance = match scheme {
        ColorScheme::System => None,
        ColorScheme::Light => NSAppearance::appearanceNamed(unsafe { NSAppearanceNameAqua }),
        ColorScheme::Dark => NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }),
    };
    window.setAppearance(appearance.as_deref());
}

fn build_progress_window(scheme: ColorScheme, mtm: MainThreadMarker) -> NativeProgressWindow {
    let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(380.0, 102.0));
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable;
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            rect,
            style,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe {
        window.setReleasedWhenClosed(false);
    }
    window.center();
    apply_window_appearance(&window, scheme);

    let title_label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
    title_label.setFont(Some(&NSFont::boldSystemFontOfSize(12.0)));
    title_label.setTextColor(Some(&NSColor::labelColor()));

    let bar = NSProgressIndicator::new(mtm);
    bar.setStyle(NSProgressIndicatorStyle::Bar);
    bar.setIndeterminate(false);
    unsafe {
        bar.setUsesThreadedAnimation(true);
    }
    bar.setMinValue(0.0);
    bar.setMaxValue(100.0);
    bar.setDoubleValue(0.0);
    bar.setTranslatesAutoresizingMaskIntoConstraints(false);

    let detail_label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
    detail_label.setFont(Some(&NSFont::systemFontOfSize(11.0)));
    detail_label.setTextColor(Some(&NSColor::secondaryLabelColor()));

    let stack = NSStackView::new(mtm);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(NSLayoutAttribute::Leading);
    stack.setSpacing(8.0);
    stack.setEdgeInsets(NSEdgeInsets {
        top: 14.0,
        left: 18.0,
        bottom: 14.0,
        right: 18.0,
    });
    stack.setTranslatesAutoresizingMaskIntoConstraints(false);

    stack.addArrangedSubview(&title_label);
    stack.addArrangedSubview(&bar);
    stack.addArrangedSubview(&detail_label);

    bar.widthAnchor()
        .constraintEqualToAnchor_constant(&stack.widthAnchor(), -36.0)
        .setActive(true);

    if let Some(content) = window.contentView() {
        content.addSubview(&stack);
        stack
            .leadingAnchor()
            .constraintEqualToAnchor(&content.leadingAnchor())
            .setActive(true);
        stack
            .trailingAnchor()
            .constraintEqualToAnchor(&content.trailingAnchor())
            .setActive(true);
        stack
            .topAnchor()
            .constraintEqualToAnchor(&content.topAnchor())
            .setActive(true);
        stack
            .bottomAnchor()
            .constraintEqualToAnchor(&content.bottomAnchor())
            .setActive(true);
    }

    NativeProgressWindow {
        window,
        title_label,
        detail_label,
        bar,
        started_at: Instant::now(),
        shown: false,
        active: false,
    }
}

pub fn begin_transfer_progress(scheme: ColorScheme) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    PROGRESS_WIN.with(|cell| {
        let mut guard = cell.borrow_mut();
        let win = guard.get_or_insert_with(|| build_progress_window(scheme, mtm));
        apply_window_appearance(&win.window, scheme);
        win.started_at = Instant::now();
        win.shown = false;
        win.active = true;
        win.bar.setDoubleValue(0.0);
    });
}

pub fn update_transfer_progress(p: &TransferProgress, scheme: ColorScheme) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    PROGRESS_WIN.with(|cell| {
        let mut guard = cell.borrow_mut();
        let win = guard.get_or_insert_with(|| build_progress_window(scheme, mtm));
        if !win.active {
            return;
        }
        apply_window_appearance(&win.window, scheme);

        let verb = match p.kind {
            TransferKind::Copy => tr("Copying"),
            TransferKind::Move => tr("Moving"),
        };
        win.window.setTitle(&NSString::from_str(verb));

        let title = if p.current_name.is_empty() {
            format!("{verb}…")
        } else if p.total_items > 1 {
            let item_num = (p.done_items + 1).min(p.total_items);
            format!(
                "{verb} \"{}\" ({item_num} / {})",
                p.current_name, p.total_items
            )
        } else {
            format!("{verb} \"{}\"", p.current_name)
        };
        win.title_label.setStringValue(&NSString::from_str(&title));

        let pct = if p.total_bytes > 0 {
            (p.copied_bytes as f64 / p.total_bytes as f64 * 100.0).clamp(0.0, 100.0)
        } else if p.total_items > 0 {
            (p.done_items as f64 / p.total_items as f64 * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        win.bar.setDoubleValue(pct);

        let detail = if p.total_bytes > 0 {
            format!(
                "{} / {} ({:.0}%)",
                format_size(p.copied_bytes),
                format_size(p.total_bytes),
                pct
            )
        } else {
            format!("{} / {}", p.done_items, p.total_items)
        };
        win.detail_label
            .setStringValue(&NSString::from_str(&detail));

        if !win.shown && (win.started_at.elapsed().as_millis() >= 150 || p.total_bytes > 5_000_000)
        {
            win.shown = true;
            win.window.makeKeyAndOrderFront(None);
        }
    });
}

pub fn finish_transfer_progress() {
    PROGRESS_WIN.with(|cell| {
        if let Some(win) = cell.borrow_mut().as_mut() {
            win.active = false;
            win.shown = false;
            win.window.orderOut(None);
        }
    });
}
