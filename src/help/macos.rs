use std::cell::RefCell;
use std::sync::OnceLock;

use gpui::App;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, ClassBuilder, Sel};
use objc2::{MainThreadMarker, class, msg_send, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSBackingStoreType, NSBox, NSBoxType, NSButton, NSColor, NSFont, NSLayoutAttribute,
    NSLayoutConstraintOrientation, NSLayoutPriorityDefaultLow, NSLayoutPriorityRequired,
    NSStackView, NSStackViewDistribution, NSTextField, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use crate::app_state::AppState;
use crate::config::ColorScheme;
use crate::i18n::tr;

const TAG_RUST_URL: isize = 1;
const TAG_GPUI_URL: isize = 2;

const RUST_URL: &str = "https://www.rust-lang.org";
const GPUI_URL: &str = "https://www.gpui.rs";

struct NativeHelpWindow {
    window: Retained<NSWindow>,
    _target: Retained<AnyObject>,
}

thread_local! {
    static HELP_WINDOW: RefCell<Option<NativeHelpWindow>> = const { RefCell::new(None) };
}

static TARGET_CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
static WINDOW_CLASS: OnceLock<&'static AnyClass> = OnceLock::new();

fn target_class() -> &'static AnyClass {
    TARGET_CLASS.get_or_init(|| {
        let mut builder = ClassBuilder::new(c"FilesHelpTarget", class!(NSObject))
            .expect("FilesHelpTarget class already registered");
        unsafe {
            builder.add_method(
                sel!(openLink:),
                on_open_link as extern "C" fn(_, Sel, *mut AnyObject),
            );
        }
        builder.register()
    })
}

fn help_window_class() -> &'static AnyClass {
    WINDOW_CLASS.get_or_init(|| {
        let mut builder = ClassBuilder::new(c"FilesHelpNSWindow", class!(NSWindow))
            .expect("FilesHelpNSWindow class already registered");
        unsafe {
            builder.add_method(
                sel!(cancelOperation:),
                on_cancel_operation as extern "C" fn(_, Sel, *mut AnyObject),
            );
        }
        builder.register()
    })
}

extern "C" fn on_cancel_operation(this: &AnyObject, _cmd: Sel, _sender: *mut AnyObject) {
    let _: () = unsafe { msg_send![this, close] };
}

extern "C" fn on_open_link(_this: &AnyObject, _cmd: Sel, sender: *mut AnyObject) {
    if sender.is_null() {
        return;
    }
    let tag: isize = unsafe { msg_send![sender, tag] };
    let url = match tag {
        TAG_RUST_URL => Some(RUST_URL),
        TAG_GPUI_URL => Some(GPUI_URL),
        _ => None,
    };
    if let Some(url) = url {
        let _ = open::that_detached(url);
    }
}

fn apply_window_appearance(window: &NSWindow, scheme: ColorScheme) {
    let appearance = match scheme {
        ColorScheme::System => None,
        ColorScheme::Light => NSAppearance::appearanceNamed(unsafe { NSAppearanceNameAqua }),
        ColorScheme::Dark => NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }),
    };
    window.setAppearance(appearance.as_deref());
}

fn make_label(
    text: &str,
    font: &NSFont,
    color: &NSColor,
    wraps: bool,
    mtm: MainThreadMarker,
) -> Retained<NSTextField> {
    let label = if wraps {
        NSTextField::wrappingLabelWithString(&NSString::from_str(text), mtm)
    } else {
        NSTextField::labelWithString(&NSString::from_str(text), mtm)
    };
    label.setFont(Some(font));
    label.setTextColor(Some(color));
    label
}

fn make_link_card(
    title: &str,
    desc: &str,
    url: &str,
    tag: isize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSBox> {
    let card = NSBox::new(mtm);
    card.setBoxType(NSBoxType::Primary);
    card.setContentViewMargins(NSSize::new(0.0, 0.0));
    card.setTitlePosition(NSTitlePosition::NoTitle);
    card.setTranslatesAutoresizingMaskIntoConstraints(false);

    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setAlignment(NSLayoutAttribute::CenterY);
    row.setSpacing(12.0);
    row.setEdgeInsets(NSEdgeInsets {
        top: 12.0,
        left: 14.0,
        bottom: 12.0,
        right: 14.0,
    });
    row.setTranslatesAutoresizingMaskIntoConstraints(false);

    let col = NSStackView::new(mtm);
    col.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    col.setAlignment(NSLayoutAttribute::Leading);
    col.setSpacing(4.0);

    let title_label = make_label(
        title,
        &NSFont::boldSystemFontOfSize(13.0),
        &NSColor::labelColor(),
        false,
        mtm,
    );
    let desc_label = make_label(
        desc,
        &NSFont::systemFontOfSize(12.0),
        &NSColor::secondaryLabelColor(),
        true,
        mtm,
    );
    desc_label.setContentCompressionResistancePriority_forOrientation(
        NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );

    let url_btn = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(url),
            Some(target),
            Some(sel!(openLink:)),
            mtm,
        )
    };
    url_btn.setBordered(false);
    url_btn.setFont(Some(&NSFont::systemFontOfSize(12.0)));
    url_btn.setContentTintColor(Some(&NSColor::linkColor()));
    url_btn.setTag(tag);

    col.addArrangedSubview(&title_label);
    col.addArrangedSubview(&desc_label);
    col.addArrangedSubview(&url_btn);

    let spacer = NSView::new(mtm);
    spacer.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
    spacer.setContentCompressionResistancePriority_forOrientation(
        1.0,
        NSLayoutConstraintOrientation::Horizontal,
    );

    let open_btn = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str("↗"),
            Some(target),
            Some(sel!(openLink:)),
            mtm,
        )
    };
    open_btn.setBordered(false);
    open_btn.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
    open_btn.setTag(tag);
    open_btn.setContentHuggingPriority_forOrientation(
        NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );

    row.addArrangedSubview(&col);
    row.addArrangedSubview(&spacer);
    row.addArrangedSubview(&open_btn);

    if let Some(card_content) = card.contentView() {
        card_content.addSubview(&row);
        row.leadingAnchor()
            .constraintEqualToAnchor(&card_content.leadingAnchor())
            .setActive(true);
        row.trailingAnchor()
            .constraintEqualToAnchor(&card_content.trailingAnchor())
            .setActive(true);
        row.topAnchor()
            .constraintEqualToAnchor(&card_content.topAnchor())
            .setActive(true);
        row.bottomAnchor()
            .constraintEqualToAnchor(&card_content.bottomAnchor())
            .setActive(true);
    }

    card
}

fn build_native_help_window(scheme: ColorScheme, mtm: MainThreadMarker) -> NativeHelpWindow {
    let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(460.0, 340.0));
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable;

    let window: Retained<NSWindow> = unsafe {
        let alloc: *mut AnyObject = msg_send![help_window_class(), alloc];
        let raw: *mut NSWindow = msg_send![
            alloc,
            initWithContentRect: rect,
            styleMask: style,
            backing: NSBackingStoreType::Buffered,
            defer: false
        ];
        Retained::from_raw(raw).expect("failed to create Help NSWindow")
    };
    window.setTitle(&NSString::from_str(tr("Help")));
    unsafe {
        window.setReleasedWhenClosed(false);
    }
    window.center();
    apply_window_appearance(&window, scheme);

    let target: Retained<AnyObject> = unsafe { msg_send![target_class(), new] };

    let root = NSStackView::new(mtm);
    root.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    root.setAlignment(NSLayoutAttribute::Leading);
    root.setDistribution(NSStackViewDistribution::Fill);
    root.setSpacing(14.0);
    root.setEdgeInsets(NSEdgeInsets {
        top: 18.0,
        left: 20.0,
        bottom: 20.0,
        right: 20.0,
    });
    root.setTranslatesAutoresizingMaskIntoConstraints(false);

    let header = NSStackView::new(mtm);
    header.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    header.setAlignment(NSLayoutAttribute::Leading);
    header.setSpacing(2.0);
    header.addArrangedSubview(&make_label(
        "Files (Rust + GPUI)",
        &NSFont::boldSystemFontOfSize(14.0),
        &NSColor::labelColor(),
        false,
        mtm,
    ));
    header.addArrangedSubview(&make_label(
        "macOS fork of GNOME Files built with Rust and GPUI.",
        &NSFont::systemFontOfSize(12.0),
        &NSColor::secondaryLabelColor(),
        true,
        mtm,
    ));

    header.setContentHuggingPriority_forOrientation(
        NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Vertical,
    );

    let rust_card = make_link_card(
        "Rust",
        "Memory-safe systems programming language powering file operations and native macOS bindings.",
        RUST_URL,
        TAG_RUST_URL,
        &target,
        mtm,
    );
    let gpui_card = make_link_card(
        "GPUI",
        "Hardware-accelerated GPU UI framework (Metal on macOS) used to render the entire interface.",
        GPUI_URL,
        TAG_GPUI_URL,
        &target,
        mtm,
    );

    root.addArrangedSubview(&header);
    root.addArrangedSubview(&rust_card);
    root.addArrangedSubview(&gpui_card);

    header
        .widthAnchor()
        .constraintEqualToAnchor_constant(&root.widthAnchor(), -40.0)
        .setActive(true);
    rust_card
        .widthAnchor()
        .constraintEqualToAnchor_constant(&root.widthAnchor(), -40.0)
        .setActive(true);
    gpui_card
        .widthAnchor()
        .constraintEqualToAnchor_constant(&root.widthAnchor(), -40.0)
        .setActive(true);

    if let Some(content) = window.contentView() {
        content.addSubview(&root);
        root.leadingAnchor()
            .constraintEqualToAnchor(&content.leadingAnchor())
            .setActive(true);
        root.trailingAnchor()
            .constraintEqualToAnchor(&content.trailingAnchor())
            .setActive(true);
        root.topAnchor()
            .constraintEqualToAnchor(&content.topAnchor())
            .setActive(true);
        root.bottomAnchor()
            .constraintEqualToAnchor(&content.bottomAnchor())
            .setActive(true);
        content.layoutSubtreeIfNeeded();
        let fit = root.fittingSize();
        window.setContentSize(NSSize::new(460.0, fit.height));
        window.center();
    }

    NativeHelpWindow {
        window,
        _target: target,
    }
}

pub fn open_native_help_window(cx: &mut App) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let scheme = cx.global::<AppState>().settings.color_scheme;
    HELP_WINDOW.with(|cell| {
        let mut guard = cell.borrow_mut();
        let help = guard.get_or_insert_with(|| build_native_help_window(scheme, mtm));
        apply_window_appearance(&help.window, scheme);
        if help.window.isMiniaturized() {
            help.window.deminiaturize(None);
        }
        help.window.makeKeyAndOrderFront(None);
    });
}

pub fn sync_help_window_appearance(scheme: ColorScheme) {
    HELP_WINDOW.with(|cell| {
        if let Some(help) = cell.borrow().as_ref() {
            apply_window_appearance(&help.window, scheme);
        }
    });
}
