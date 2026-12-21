use std::cell::RefCell;
use std::path::Path;
use std::sync::OnceLock;

use gpui::App;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{MainThreadMarker, class, msg_send, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSBackingStoreType, NSButton, NSControlStateValueOff, NSControlStateValueOn, NSFont,
    NSImageView, NSLayoutAttribute, NSLayoutConstraintOrientation, NSLayoutPriorityDefaultLow,
    NSLayoutPriorityRequired, NSStackView, NSTextField, NSUserInterfaceLayoutOrientation, NSView,
    NSWindow, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use crate::config::ColorScheme;
use crate::fs_ops::{ConflictAction, TransferKind};
use crate::i18n::tr;

type ResolveCallback = Box<dyn FnOnce(Option<(ConflictAction, bool)>, &mut App)>;

enum ConflictEvent {
    Skip(bool),
    Stop,
    Replace(bool),
}

struct NativeConflictDialog {
    window: Retained<NSWindow>,
    target: Retained<AnyObject>,
    icon_view: Retained<NSImageView>,
    message_label: Retained<NSTextField>,
    apply_all_checkbox: Retained<NSButton>,
    skip_btn: Retained<NSButton>,
    stop_btn: Retained<NSButton>,
    replace_btn: Retained<NSButton>,
    pending_callback: Option<ResolveCallback>,
}

thread_local! {
    static CONFLICT_DIALOG: RefCell<Option<NativeConflictDialog>> = const { RefCell::new(None) };
    static CONFLICT_SENDER: RefCell<Option<async_channel::Sender<ConflictEvent>>> = const { RefCell::new(None) };
}

static TARGET_CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
static WINDOW_CLASS: OnceLock<&'static AnyClass> = OnceLock::new();

fn target_class() -> &'static AnyClass {
    TARGET_CLASS.get_or_init(|| {
        let mut builder = ClassBuilder::new(c"FilesConflictDialogTarget", class!(NSObject))
            .expect("FilesConflictDialogTarget class already registered");
        unsafe {
            builder.add_method(
                sel!(skipClicked:),
                on_skip_clicked as extern "C" fn(_, Sel, *mut AnyObject),
            );
            builder.add_method(
                sel!(stopClicked:),
                on_stop_clicked as extern "C" fn(_, Sel, *mut AnyObject),
            );
            builder.add_method(
                sel!(replaceClicked:),
                on_replace_clicked as extern "C" fn(_, Sel, *mut AnyObject),
            );
            builder.add_method(
                sel!(windowShouldClose:),
                on_window_should_close as extern "C" fn(_, Sel, *mut AnyObject) -> Bool,
            );
        }
        builder.register()
    })
}

fn conflict_window_class() -> &'static AnyClass {
    WINDOW_CLASS.get_or_init(|| {
        let mut builder = ClassBuilder::new(c"FilesConflictNSWindow", class!(NSWindow))
            .expect("FilesConflictNSWindow class already registered");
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
    let _: () = unsafe { msg_send![this, orderOut: std::ptr::null::<AnyObject>()] };
    send_conflict_event(ConflictEvent::Stop);
}

extern "C" fn on_window_should_close(
    _this: &AnyObject,
    _cmd: Sel,
    _sender: *mut AnyObject,
) -> Bool {
    hide_conflict_window();
    send_conflict_event(ConflictEvent::Stop);
    Bool::NO
}

extern "C" fn on_skip_clicked(_this: &AnyObject, _cmd: Sel, _sender: *mut AnyObject) {
    let apply_all = read_apply_all();
    hide_conflict_window();
    send_conflict_event(ConflictEvent::Skip(apply_all));
}

extern "C" fn on_stop_clicked(_this: &AnyObject, _cmd: Sel, _sender: *mut AnyObject) {
    hide_conflict_window();
    send_conflict_event(ConflictEvent::Stop);
}

extern "C" fn on_replace_clicked(_this: &AnyObject, _cmd: Sel, _sender: *mut AnyObject) {
    let apply_all = read_apply_all();
    hide_conflict_window();
    send_conflict_event(ConflictEvent::Replace(apply_all));
}

fn read_apply_all() -> bool {
    CONFLICT_DIALOG.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|g| {
                g.as_ref()
                    .map(|dlg| dlg.apply_all_checkbox.state() == NSControlStateValueOn)
            })
            .unwrap_or(false)
    })
}

fn hide_conflict_window() {
    let win = CONFLICT_DIALOG.with(|cell| {
        cell.try_borrow()
            .ok()
            .and_then(|g| g.as_ref().map(|dlg| dlg.window.clone()))
    });
    if let Some(win) = win {
        win.orderOut(None);
    }
}

fn send_conflict_event(event: ConflictEvent) {
    let sender = CONFLICT_SENDER.with(|cell| cell.try_borrow().ok().and_then(|g| g.clone()));
    if let Some(tx) = sender {
        let _ = tx.try_send(event);
    }
}

fn apply_window_appearance(window: &NSWindow, scheme: ColorScheme) {
    let appearance = match scheme {
        ColorScheme::Light => unsafe { NSAppearance::appearanceNamed(NSAppearanceNameAqua) },
        ColorScheme::Dark => unsafe { NSAppearance::appearanceNamed(NSAppearanceNameDarkAqua) },
        ColorScheme::System => None,
    };
    window.setAppearance(appearance.as_deref());
}

fn build_conflict_dialog(mtm: MainThreadMarker) -> NativeConflictDialog {
    let target: Retained<AnyObject> = unsafe { msg_send![target_class(), new] };

    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable;
    let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(450.0, 128.0));
    let window: Retained<NSWindow> = unsafe {
        let alloc: *mut AnyObject = msg_send![conflict_window_class(), alloc];
        let win_ptr: *mut NSWindow = msg_send![
            alloc,
            initWithContentRect: frame,
            styleMask: style,
            backing: NSBackingStoreType::Buffered,
            defer: false
        ];
        Retained::from_raw(win_ptr).expect("NSWindow allocation failed")
    };
    window.setTitle(&NSString::from_str(""));
    unsafe {
        window.setReleasedWhenClosed(false);
        let _: () = msg_send![&*window, setDelegate: &*target];
    }

    let icon_view = NSImageView::new(mtm);
    icon_view.setTranslatesAutoresizingMaskIntoConstraints(false);
    icon_view
        .widthAnchor()
        .constraintEqualToConstant(48.0)
        .setActive(true);
    icon_view
        .heightAnchor()
        .constraintEqualToConstant(48.0)
        .setActive(true);

    let message_label = NSTextField::wrappingLabelWithString(&NSString::from_str(""), mtm);
    message_label.setFont(Some(&NSFont::systemFontOfSize(13.0)));
    message_label.setUsesSingleLineMode(false);
    message_label.setPreferredMaxLayoutWidth(346.0);
    message_label.setContentCompressionResistancePriority_forOrientation(
        NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Vertical,
    );

    let top_row = NSStackView::new(mtm);
    top_row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    top_row.setAlignment(NSLayoutAttribute::Top);
    top_row.setSpacing(14.0);
    top_row.addArrangedSubview(&icon_view);
    top_row.addArrangedSubview(&message_label);

    let apply_all_checkbox = unsafe {
        NSButton::checkboxWithTitle_target_action(
            &NSString::from_str(&tr("Apply to All")),
            Some(&*target),
            None,
            mtm,
        )
    };

    let spacer = NSView::new(mtm);
    spacer.setTranslatesAutoresizingMaskIntoConstraints(false);
    spacer.setContentHuggingPriority_forOrientation(
        NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );

    let skip_btn = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(&tr("Skip")),
            Some(&*target),
            Some(sel!(skipClicked:)),
            mtm,
        )
    };
    let stop_btn = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(&tr("Stop")),
            Some(&*target),
            Some(sel!(stopClicked:)),
            mtm,
        )
    };
    let replace_btn = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(&tr("Replace")),
            Some(&*target),
            Some(sel!(replaceClicked:)),
            mtm,
        )
    };
    replace_btn.setKeyEquivalent(&NSString::from_str("\r"));

    for btn in [&skip_btn, &stop_btn, &replace_btn] {
        btn.setContentHuggingPriority_forOrientation(
            NSLayoutPriorityRequired,
            NSLayoutConstraintOrientation::Horizontal,
        );
    }

    let bottom_row = NSStackView::new(mtm);
    bottom_row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    bottom_row.setAlignment(NSLayoutAttribute::CenterY);
    bottom_row.setSpacing(8.0);
    bottom_row.addArrangedSubview(&apply_all_checkbox);
    bottom_row.addArrangedSubview(&spacer);
    bottom_row.addArrangedSubview(&skip_btn);
    bottom_row.addArrangedSubview(&stop_btn);
    bottom_row.addArrangedSubview(&replace_btn);

    let root = NSStackView::new(mtm);
    root.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    root.setAlignment(NSLayoutAttribute::Leading);
    root.setSpacing(16.0);
    root.setEdgeInsets(NSEdgeInsets {
        top: 16.0,
        left: 20.0,
        bottom: 16.0,
        right: 20.0,
    });
    root.setTranslatesAutoresizingMaskIntoConstraints(false);
    root.addArrangedSubview(&top_row);
    root.addArrangedSubview(&bottom_row);

    bottom_row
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
        window.setContentSize(NSSize::new(450.0, fit.height));
        window.center();
    }

    NativeConflictDialog {
        window,
        target,
        icon_view,
        message_label,
        apply_all_checkbox,
        skip_btn,
        stop_btn,
        replace_btn,
        pending_callback: None,
    }
}

fn conflict_message(name: &str, is_dir: bool, kind: TransferKind) -> String {
    let template = match (is_dir, kind) {
        (true, TransferKind::Copy) => tr(
            "A folder named “%s” already exists in this location. Do you want to replace it with the one you’re copying?",
        ),
        (true, TransferKind::Move) => tr(
            "A folder named “%s” already exists in this location. Do you want to replace it with the one you’re moving?",
        ),
        (false, TransferKind::Copy) => tr(
            "An item named “%s” already exists in this location. Do you want to replace it with the one you’re copying?",
        ),
        (false, TransferKind::Move) => tr(
            "An item named “%s” already exists in this location. Do you want to replace it with the one you’re moving?",
        ),
    };
    template.replace("%s", name)
}

pub fn open_native_conflict_dialog(
    name: &str,
    icon_path: &Path,
    is_dir: bool,
    kind: TransferKind,
    scheme: ColorScheme,
    cx: &mut App,
    on_resolve: impl FnOnce(Option<(ConflictAction, bool)>, &mut App) + 'static,
) {
    let Some(mtm) = MainThreadMarker::new() else {
        on_resolve(None, cx);
        return;
    };

    let needs_rx = CONFLICT_SENDER.with(|cell| cell.borrow().is_none());
    if needs_rx {
        let (tx, rx) = async_channel::unbounded::<ConflictEvent>();
        CONFLICT_SENDER.with(|cell| *cell.borrow_mut() = Some(tx));
        cx.spawn(async move |cx| {
            while let Ok(ev) = rx.recv().await {
                cx.update(|cx| {
                    let cb = CONFLICT_DIALOG.with(|cell| {
                        cell.try_borrow_mut()
                            .ok()
                            .and_then(|mut g| g.as_mut().and_then(|d| d.pending_callback.take()))
                    });
                    if let Some(cb) = cb {
                        let res = match ev {
                            ConflictEvent::Skip(all) => Some((ConflictAction::Skip, all)),
                            ConflictEvent::Stop => None,
                            ConflictEvent::Replace(all) => Some((ConflictAction::Replace, all)),
                        };
                        cb(res, cx);
                    }
                });
            }
        })
        .detach();
    }

    let win = CONFLICT_DIALOG.with(|cell| {
        let mut guard = cell.borrow_mut();
        let dlg = guard.get_or_insert_with(|| build_conflict_dialog(mtm));

        let _ = &dlg.target;
        apply_window_appearance(&dlg.window, scheme);

        let icon = NSWorkspace::sharedWorkspace()
            .iconForFile(&NSString::from_str(&icon_path.to_string_lossy()));
        icon.setSize(NSSize::new(48.0, 48.0));
        dlg.icon_view.setImage(Some(&icon));

        let msg = conflict_message(name, is_dir, kind);
        dlg.message_label.setStringValue(&NSString::from_str(&msg));
        dlg.apply_all_checkbox
            .setTitle(&NSString::from_str(&tr("Apply to All")));
        dlg.apply_all_checkbox.setState(NSControlStateValueOff);
        dlg.skip_btn.setTitle(&NSString::from_str(&tr("Skip")));
        dlg.stop_btn.setTitle(&NSString::from_str(&tr("Stop")));
        dlg.replace_btn
            .setTitle(&NSString::from_str(&tr("Replace")));

        dlg.pending_callback = Some(Box::new(on_resolve));

        if let Some(cv) = dlg.window.contentView() {
            cv.layoutSubtreeIfNeeded();
            let fitting = cv.fittingSize();
            dlg.window
                .setContentSize(NSSize::new(450.0, fitting.height));
        }
        dlg.window.center();
        dlg.window.clone()
    });

    win.makeKeyAndOrderFront(None);
}
