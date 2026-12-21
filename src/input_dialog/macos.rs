use std::cell::RefCell;
use std::sync::OnceLock;

use gpui::App;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, ClassBuilder, Sel};
use objc2::{MainThreadMarker, class, msg_send, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSBackingStoreType, NSButton, NSColor, NSFont, NSLayoutAttribute,
    NSLayoutConstraintOrientation, NSLayoutPriorityRequired, NSSegmentSwitchTracking,
    NSSegmentedControl, NSStackView, NSTextField, NSUserInterfaceLayoutOrientation, NSView,
    NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSPoint, NSRange, NSRect, NSSize, NSString};

use crate::config::ColorScheme;
use crate::i18n::tr;

type ConfirmCallback = Box<dyn FnOnce(String, &mut App)>;

struct NativeInputDialog {
    window: Retained<NSWindow>,
    target: Retained<AnyObject>,
    prompt_label: Retained<NSTextField>,
    text_field: Retained<NSTextField>,
    case_seg: Retained<NSSegmentedControl>,
    cancel_btn: Retained<NSButton>,
    ok_btn: Retained<NSButton>,
    preserve_ext: bool,
    pending_callback: Option<ConfirmCallback>,
}

thread_local! {
    static INPUT_DIALOG: RefCell<Option<NativeInputDialog>> = const { RefCell::new(None) };
    static INPUT_SENDER: RefCell<Option<async_channel::Sender<String>>> = const { RefCell::new(None) };
}

static TARGET_CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
static WINDOW_CLASS: OnceLock<&'static AnyClass> = OnceLock::new();

fn target_class() -> &'static AnyClass {
    TARGET_CLASS.get_or_init(|| {
        let mut builder = ClassBuilder::new(c"FilesInputDialogTarget", class!(NSObject))
            .expect("FilesInputDialogTarget class already registered");
        unsafe {
            builder.add_method(
                sel!(confirmDialog:),
                on_confirm_dialog as extern "C" fn(_, Sel, *mut AnyObject),
            );
            builder.add_method(
                sel!(cancelDialog:),
                on_cancel_dialog as extern "C" fn(_, Sel, *mut AnyObject),
            );
            builder.add_method(
                sel!(caseChanged:),
                on_case_changed as extern "C" fn(_, Sel, *mut AnyObject),
            );
        }
        builder.register()
    })
}

fn input_window_class() -> &'static AnyClass {
    WINDOW_CLASS.get_or_init(|| {
        let mut builder = ClassBuilder::new(c"FilesInputNSWindow", class!(NSWindow))
            .expect("FilesInputNSWindow class already registered");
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
    INPUT_DIALOG.with(|cell| {
        if let Ok(mut guard) = cell.try_borrow_mut()
            && let Some(dlg) = guard.as_mut()
        {
            dlg.pending_callback = None;
        }
    });
}

extern "C" fn on_cancel_dialog(_this: &AnyObject, _cmd: Sel, _sender: *mut AnyObject) {
    let win = INPUT_DIALOG.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else {
            return None;
        };
        let dlg = guard.as_mut()?;
        dlg.pending_callback = None;
        Some(dlg.window.clone())
    });
    if let Some(win) = win {
        win.orderOut(None);
    }
}

fn transform_case(raw: &str, mode: isize, preserve_ext: bool) -> String {
    let (stem, ext) = if preserve_ext {
        if let Some(dot) = raw.rfind('.')
            && dot > 0
        {
            (&raw[..dot], &raw[dot..])
        } else {
            (raw, "")
        }
    } else {
        (raw, "")
    };

    let transformed = match mode {
        0 => stem.to_lowercase(),
        1 => {
            let mut out = String::with_capacity(stem.len());
            let mut cap_next = true;
            for ch in stem.chars() {
                if ch.is_alphanumeric() {
                    if cap_next {
                        for uc in ch.to_uppercase() {
                            out.push(uc);
                        }
                        cap_next = false;
                    } else {
                        for lc in ch.to_lowercase() {
                            out.push(lc);
                        }
                    }
                } else {
                    out.push(ch);
                    cap_next = true;
                }
            }
            out
        }
        2 => stem.to_uppercase(),
        _ => stem.to_string(),
    };
    format!("{transformed}{ext}")
}

extern "C" fn on_case_changed(_this: &AnyObject, _cmd: Sel, sender: *mut AnyObject) {
    if sender.is_null() {
        return;
    }
    let idx: isize = unsafe { msg_send![sender, selectedSegment] };
    INPUT_DIALOG.with(|cell| {
        if let Ok(guard) = cell.try_borrow()
            && let Some(dlg) = guard.as_ref()
        {
            let current = dlg.text_field.stringValue().to_string();
            let next = transform_case(&current, idx, dlg.preserve_ext);
            dlg.text_field.setStringValue(&NSString::from_str(&next));
        }
    });
}

extern "C" fn on_confirm_dialog(_this: &AnyObject, _cmd: Sel, _sender: *mut AnyObject) {
    let result = INPUT_DIALOG.with(|cell| {
        let Ok(mut guard) = cell.try_borrow_mut() else {
            return None;
        };
        let dlg = guard.as_mut()?;
        let s = dlg.text_field.stringValue().to_string();
        Some((s, dlg.window.clone()))
    });
    if let Some((text, win)) = result {
        win.orderOut(None);
        INPUT_SENDER.with(|cell| {
            if let Some(tx) = cell.borrow().as_ref() {
                let _ = tx.try_send(text);
            }
        });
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

fn build_input_dialog(scheme: ColorScheme, mtm: MainThreadMarker) -> NativeInputDialog {
    let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(380.0, 136.0));
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable;

    let window: Retained<NSWindow> = unsafe {
        let alloc: *mut AnyObject = msg_send![input_window_class(), alloc];
        let raw: *mut NSWindow = msg_send![
            alloc,
            initWithContentRect: rect,
            styleMask: style,
            backing: NSBackingStoreType::Buffered,
            defer: false
        ];
        Retained::from_raw(raw).expect("failed to create Input NSWindow")
    };
    unsafe {
        window.setReleasedWhenClosed(false);
    }
    window.center();
    apply_window_appearance(&window, scheme);

    let target: Retained<AnyObject> = unsafe { msg_send![target_class(), new] };

    let prompt_label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
    prompt_label.setFont(Some(&NSFont::boldSystemFontOfSize(12.0)));
    prompt_label.setTextColor(Some(&NSColor::secondaryLabelColor()));

    let text_field = NSTextField::textFieldWithString(&NSString::from_str(""), mtm);
    text_field.setFont(Some(&NSFont::systemFontOfSize(13.0)));
    text_field.setTranslatesAutoresizingMaskIntoConstraints(false);
    unsafe {
        text_field.setTarget(Some(&target));
        text_field.setAction(Some(sel!(confirmDialog:)));
    }

    let seg_labels = [
        NSString::from_str(tr("Lowercase")),
        NSString::from_str(tr("Title Case")),
        NSString::from_str(tr("Uppercase")),
    ];
    let seg_refs: Vec<&NSString> = seg_labels.iter().map(|s| s.as_ref()).collect();
    let seg_array = NSArray::from_slice(&seg_refs);
    let case_seg = unsafe {
        NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
            &seg_array,
            NSSegmentSwitchTracking::Momentary,
            Some(&target),
            Some(sel!(caseChanged:)),
            mtm,
        )
    };
    case_seg.setTranslatesAutoresizingMaskIntoConstraints(false);

    let cancel_btn = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(tr("Cancel")),
            Some(&target),
            Some(sel!(cancelDialog:)),
            mtm,
        )
    };
    cancel_btn.setKeyEquivalent(&NSString::from_str("\u{1b}"));
    cancel_btn.setContentHuggingPriority_forOrientation(
        NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );

    let ok_btn = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str("OK"),
            Some(&target),
            Some(sel!(confirmDialog:)),
            mtm,
        )
    };
    ok_btn.setKeyEquivalent(&NSString::from_str("\r"));
    ok_btn.setContentHuggingPriority_forOrientation(
        NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );

    let spacer = NSView::new(mtm);
    spacer.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
    spacer.setContentCompressionResistancePriority_forOrientation(
        1.0,
        NSLayoutConstraintOrientation::Horizontal,
    );

    let btn_row = NSStackView::new(mtm);
    btn_row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    btn_row.setAlignment(NSLayoutAttribute::CenterY);
    btn_row.setSpacing(8.0);
    btn_row.addArrangedSubview(&spacer);
    btn_row.addArrangedSubview(&cancel_btn);
    btn_row.addArrangedSubview(&ok_btn);

    let root = NSStackView::new(mtm);
    root.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    root.setAlignment(NSLayoutAttribute::Leading);
    root.setSpacing(10.0);
    root.setEdgeInsets(NSEdgeInsets {
        top: 16.0,
        left: 20.0,
        bottom: 16.0,
        right: 20.0,
    });
    root.setTranslatesAutoresizingMaskIntoConstraints(false);

    root.addArrangedSubview(&prompt_label);
    root.addArrangedSubview(&text_field);
    root.addArrangedSubview(&case_seg);
    root.addArrangedSubview(&btn_row);

    text_field
        .widthAnchor()
        .constraintEqualToAnchor_constant(&root.widthAnchor(), -40.0)
        .setActive(true);
    btn_row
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
        window.setContentSize(NSSize::new(380.0, fit.height));
        window.center();
    }

    NativeInputDialog {
        window,
        target,
        prompt_label,
        text_field,
        case_seg,
        cancel_btn,
        ok_btn,
        preserve_ext: false,
        pending_callback: None,
    }
}

pub fn open_native_input_dialog(
    title: &str,
    prompt: &str,
    action_label: &str,
    initial_text: &str,
    select_stem_only: bool,
    show_case_controls: bool,
    scheme: ColorScheme,
    cx: &mut App,
    on_confirm: impl FnOnce(String, &mut App) + 'static,
) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };

    let needs_channel = INPUT_SENDER.with(|cell| cell.borrow().is_none());
    if needs_channel {
        let (tx, rx) = async_channel::unbounded::<String>();
        INPUT_SENDER.with(|cell| {
            *cell.borrow_mut() = Some(tx);
        });
        cx.spawn(async move |cx| {
            while let Ok(text) = rx.recv().await {
                let cb = INPUT_DIALOG.with(|cell| {
                    cell.borrow_mut()
                        .as_mut()
                        .and_then(|dlg| dlg.pending_callback.take())
                });
                if let Some(cb) = cb {
                    let _ = cx.update(|cx| cb(text, cx));
                }
            }
        })
        .detach();
    }

    let utf16_len = initial_text.encode_utf16().count();
    let sel_len = if select_stem_only {
        if let Some(dot) = initial_text.rfind('.')
            && dot > 0
        {
            initial_text[..dot].encode_utf16().count()
        } else {
            utf16_len
        }
    } else {
        utf16_len
    };

    INPUT_DIALOG.with(|cell| {
        let mut guard = cell.borrow_mut();
        let dlg = guard.get_or_insert_with(|| build_input_dialog(scheme, mtm));
        let _ = &dlg.target;
        apply_window_appearance(&dlg.window, scheme);
        dlg.window.setTitle(&NSString::from_str(title));
        dlg.prompt_label.setStringValue(&NSString::from_str(prompt));
        dlg.case_seg.setHidden(!show_case_controls);
        dlg.preserve_ext = select_stem_only;
        dlg.cancel_btn.setTitle(&NSString::from_str(tr("Cancel")));
        dlg.ok_btn.setTitle(&NSString::from_str(action_label));
        dlg.text_field
            .setStringValue(&NSString::from_str(initial_text));
        dlg.pending_callback = Some(Box::new(on_confirm));
        if let Some(content) = dlg.window.contentView() {
            content.layoutSubtreeIfNeeded();
            if let Some(root) = content.subviews().firstObject() {
                let fit = root.fittingSize();
                dlg.window.setContentSize(NSSize::new(380.0, fit.height));
            }
        }
        dlg.window.makeKeyAndOrderFront(None);
        dlg.window.makeFirstResponder(Some(&dlg.text_field));
        if select_stem_only {
            let editor: *mut AnyObject = unsafe { msg_send![&*dlg.text_field, currentEditor] };
            if !editor.is_null() {
                let _: () =
                    unsafe { msg_send![editor, setSelectedRange: NSRange::new(0, sel_len)] };
            }
        }
    });
}
