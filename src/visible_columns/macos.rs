use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::OnceLock;

use gpui::App;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, ClassBuilder, Sel};
use objc2::{MainThreadMarker, class, msg_send, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSBackingStoreType, NSBox, NSBoxType, NSButton, NSColor, NSControlStateValueOff,
    NSControlStateValueOn, NSFont, NSLayoutAttribute, NSLayoutConstraintOrientation,
    NSLayoutPriorityDefaultLow, NSLayoutPriorityRequired, NSStackView, NSStackViewDistribution,
    NSSwitch, NSTextField, NSTitlePosition, NSUserInterfaceLayoutOrientation, NSView, NSWindow,
    NSWindowStyleMask,
};
use objc2_foundation::{NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use crate::app_state::{AppState, notify_all_windows_settings};
use crate::config::{ColorScheme, ListColumnConfig, Settings};
use crate::i18n::tr;

const TAG_MOVE_UP_BASE: isize = 1000;
const TAG_MOVE_DOWN_BASE: isize = 2000;
const TAG_TOGGLE_COL_BASE: isize = 3000;
const TAG_TOGGLE_FOLDER_ONLY: isize = 9000;

#[derive(Debug, Clone)]
enum VisibleColumnsAction {
    MoveUp(usize),
    MoveDown(usize),
    ToggleColumn(usize),
    ToggleFolderOnly,
}

struct NativeVisibleColumnsWindow {
    window: Retained<NSWindow>,
    target: Retained<AnyObject>,
    current_dir: Option<PathBuf>,
    subtitle: String,
}

thread_local! {
    static VC_WINDOW: RefCell<Option<NativeVisibleColumnsWindow>> = const { RefCell::new(None) };
    static VC_SENDER: RefCell<Option<async_channel::Sender<VisibleColumnsAction>>> = const { RefCell::new(None) };
}

static TARGET_CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
static WINDOW_CLASS: OnceLock<&'static AnyClass> = OnceLock::new();

fn target_class() -> &'static AnyClass {
    TARGET_CLASS.get_or_init(|| {
        let mut builder = ClassBuilder::new(c"FilesVisibleColumnsTarget", class!(NSObject))
            .expect("FilesVisibleColumnsTarget class already registered");
        unsafe {
            builder.add_method(
                sel!(controlAction:),
                on_control_action as extern "C" fn(_, Sel, *mut AnyObject),
            );
        }
        builder.register()
    })
}

fn vc_window_class() -> &'static AnyClass {
    WINDOW_CLASS.get_or_init(|| {
        let mut builder = ClassBuilder::new(c"FilesVisibleColumnsNSWindow", class!(NSWindow))
            .expect("FilesVisibleColumnsNSWindow class already registered");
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

extern "C" fn on_control_action(_this: &AnyObject, _cmd: Sel, sender: *mut AnyObject) {
    if sender.is_null() {
        return;
    }
    let tag: isize = unsafe { msg_send![sender, tag] };
    let action = if tag == TAG_TOGGLE_FOLDER_ONLY {
        Some(VisibleColumnsAction::ToggleFolderOnly)
    } else if (TAG_MOVE_UP_BASE..TAG_MOVE_DOWN_BASE).contains(&tag) {
        Some(VisibleColumnsAction::MoveUp(
            (tag - TAG_MOVE_UP_BASE) as usize,
        ))
    } else if (TAG_MOVE_DOWN_BASE..TAG_TOGGLE_COL_BASE).contains(&tag) {
        Some(VisibleColumnsAction::MoveDown(
            (tag - TAG_MOVE_DOWN_BASE) as usize,
        ))
    } else if tag >= TAG_TOGGLE_COL_BASE {
        Some(VisibleColumnsAction::ToggleColumn(
            (tag - TAG_TOGGLE_COL_BASE) as usize,
        ))
    } else {
        None
    };

    if let Some(action) = action {
        VC_SENDER.with(|cell| {
            if let Some(tx) = cell.borrow().as_ref() {
                let _ = tx.try_send(action);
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

fn make_label(
    text: &str,
    font: &NSFont,
    color: &NSColor,
    mtm: MainThreadMarker,
) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    label.setFont(Some(font));
    label.setTextColor(Some(color));
    label
}

fn make_separator(mtm: MainThreadMarker) -> Retained<NSView> {
    let container = NSView::new(mtm);
    container.setTranslatesAutoresizingMaskIntoConstraints(false);

    let sep = NSBox::new(mtm);
    sep.setBoxType(NSBoxType::Separator);
    sep.setTranslatesAutoresizingMaskIntoConstraints(false);
    container.addSubview(&sep);

    sep.leadingAnchor()
        .constraintEqualToAnchor_constant(&container.leadingAnchor(), 14.0)
        .setActive(true);
    sep.trailingAnchor()
        .constraintEqualToAnchor_constant(&container.trailingAnchor(), -14.0)
        .setActive(true);
    sep.topAnchor()
        .constraintEqualToAnchor(&container.topAnchor())
        .setActive(true);
    sep.bottomAnchor()
        .constraintEqualToAnchor(&container.bottomAnchor())
        .setActive(true);

    container
}

fn make_arrow_btn(
    title: &str,
    tag: isize,
    enabled: bool,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let btn = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str(title),
            Some(target),
            Some(sel!(controlAction:)),
            mtm,
        )
    };
    btn.setBordered(false);
    btn.setFont(Some(&NSFont::systemFontOfSize(12.0)));
    btn.setEnabled(enabled);
    btn.setTag(tag);
    btn.setContentHuggingPriority_forOrientation(
        NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );
    btn
}

fn populate_window(vc: &NativeVisibleColumnsWindow, settings: &Settings, mtm: MainThreadMarker) {
    apply_window_appearance(&vc.window, settings.color_scheme);
    vc.window
        .setTitle(&NSString::from_str(tr("Visible Columns")));
    vc.window.setSubtitle(&NSString::from_str(&vc.subtitle));

    let is_folder_custom = vc
        .current_dir
        .as_ref()
        .is_some_and(|d| settings.folder_list_columns.contains_key(d));
    let columns: Vec<ListColumnConfig> =
        settings.columns_for_dir(vc.current_dir.as_deref()).to_vec();
    let col_count = columns.len();

    let card = NSBox::new(mtm);
    card.setBoxType(NSBoxType::Primary);
    card.setContentViewMargins(NSSize::new(0.0, 0.0));
    card.setTitlePosition(NSTitlePosition::NoTitle);
    card.setTranslatesAutoresizingMaskIntoConstraints(false);

    let card_stack = NSStackView::new(mtm);
    card_stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    card_stack.setAlignment(NSLayoutAttribute::Leading);
    card_stack.setDistribution(NSStackViewDistribution::Fill);
    card_stack.setSpacing(0.0);
    card_stack.setTranslatesAutoresizingMaskIntoConstraints(false);

    // Fixed "Name" row
    let name_row = NSStackView::new(mtm);
    name_row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    name_row.setAlignment(NSLayoutAttribute::CenterY);
    name_row.setEdgeInsets(NSEdgeInsets {
        top: 11.0,
        left: 52.0,
        bottom: 11.0,
        right: 14.0,
    });
    name_row.addArrangedSubview(&make_label(
        tr("Name"),
        &NSFont::systemFontOfSize(13.0),
        &NSColor::labelColor(),
        mtm,
    ));
    card_stack.addArrangedSubview(&name_row);
    name_row
        .widthAnchor()
        .constraintEqualToAnchor(&card_stack.widthAnchor())
        .setActive(true);

    for (idx, col_cfg) in columns.iter().enumerate() {
        let sep = make_separator(mtm);
        card_stack.addArrangedSubview(&sep);
        sep.widthAnchor()
            .constraintEqualToAnchor(&card_stack.widthAnchor())
            .setActive(true);

        let row = NSStackView::new(mtm);
        row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        row.setAlignment(NSLayoutAttribute::CenterY);
        row.setSpacing(8.0);
        row.setEdgeInsets(NSEdgeInsets {
            top: 10.0,
            left: 12.0,
            bottom: 10.0,
            right: 14.0,
        });

        let up_btn = make_arrow_btn(
            "↑",
            TAG_MOVE_UP_BASE + idx as isize,
            idx > 0,
            &vc.target,
            mtm,
        );
        let down_btn = make_arrow_btn(
            "↓",
            TAG_MOVE_DOWN_BASE + idx as isize,
            idx + 1 < col_count,
            &vc.target,
            mtm,
        );
        let label = make_label(
            tr(col_cfg.column.label_key()),
            &NSFont::systemFontOfSize(13.0),
            &NSColor::labelColor(),
            mtm,
        );

        let spacer = NSView::new(mtm);
        spacer.setContentHuggingPriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        spacer.setContentCompressionResistancePriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );

        let sw = NSSwitch::new(mtm);
        sw.setTag(TAG_TOGGLE_COL_BASE + idx as isize);
        sw.setState(if col_cfg.visible {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        unsafe {
            sw.setTarget(Some(&vc.target));
            sw.setAction(Some(sel!(controlAction:)));
        }
        sw.setContentHuggingPriority_forOrientation(
            NSLayoutPriorityRequired,
            NSLayoutConstraintOrientation::Horizontal,
        );

        row.addArrangedSubview(&up_btn);
        row.addArrangedSubview(&down_btn);
        row.addArrangedSubview(&label);
        row.addArrangedSubview(&spacer);
        row.addArrangedSubview(&sw);

        card_stack.addArrangedSubview(&row);
        row.widthAnchor()
            .constraintEqualToAnchor(&card_stack.widthAnchor())
            .setActive(true);
    }

    if let Some(card_content) = card.contentView() {
        card_content.addSubview(&card_stack);
        card_stack
            .leadingAnchor()
            .constraintEqualToAnchor(&card_content.leadingAnchor())
            .setActive(true);
        card_stack
            .trailingAnchor()
            .constraintEqualToAnchor(&card_content.trailingAnchor())
            .setActive(true);
        card_stack
            .topAnchor()
            .constraintEqualToAnchor(&card_content.topAnchor())
            .setActive(true);
        card_stack
            .bottomAnchor()
            .constraintEqualToAnchor(&card_content.bottomAnchor())
            .setActive(true);
    }

    let root_stack = NSStackView::new(mtm);
    root_stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    root_stack.setAlignment(NSLayoutAttribute::Leading);
    root_stack.setSpacing(12.0);
    root_stack.setEdgeInsets(NSEdgeInsets {
        top: 16.0,
        left: 16.0,
        bottom: 16.0,
        right: 16.0,
    });
    root_stack.setTranslatesAutoresizingMaskIntoConstraints(false);
    root_stack.addArrangedSubview(&card);
    card.widthAnchor()
        .constraintEqualToAnchor_constant(&root_stack.widthAnchor(), -32.0)
        .setActive(true);

    if vc.current_dir.is_some() {
        let scope_card = NSBox::new(mtm);
        scope_card.setBoxType(NSBoxType::Primary);
        scope_card.setContentViewMargins(NSSize::new(0.0, 0.0));
        scope_card.setTitlePosition(NSTitlePosition::NoTitle);
        scope_card.setTranslatesAutoresizingMaskIntoConstraints(false);

        let scope_row = NSStackView::new(mtm);
        scope_row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        scope_row.setAlignment(NSLayoutAttribute::CenterY);
        scope_row.setSpacing(8.0);
        scope_row.setEdgeInsets(NSEdgeInsets {
            top: 10.0,
            left: 14.0,
            bottom: 10.0,
            right: 14.0,
        });
        scope_row.setTranslatesAutoresizingMaskIntoConstraints(false);

        let scope_label = make_label(
            tr("Only Apply to Current Folder"),
            &NSFont::systemFontOfSize(13.0),
            &NSColor::labelColor(),
            mtm,
        );
        scope_label.setContentCompressionResistancePriority_forOrientation(
            NSLayoutPriorityDefaultLow,
            NSLayoutConstraintOrientation::Horizontal,
        );

        let spacer = NSView::new(mtm);
        spacer.setContentHuggingPriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );
        spacer.setContentCompressionResistancePriority_forOrientation(
            1.0,
            NSLayoutConstraintOrientation::Horizontal,
        );

        let scope_sw = NSSwitch::new(mtm);
        scope_sw.setTag(TAG_TOGGLE_FOLDER_ONLY);
        scope_sw.setState(if is_folder_custom {
            NSControlStateValueOn
        } else {
            NSControlStateValueOff
        });
        unsafe {
            scope_sw.setTarget(Some(&vc.target));
            scope_sw.setAction(Some(sel!(controlAction:)));
        }
        scope_sw.setContentHuggingPriority_forOrientation(
            NSLayoutPriorityRequired,
            NSLayoutConstraintOrientation::Horizontal,
        );

        scope_row.addArrangedSubview(&scope_label);
        scope_row.addArrangedSubview(&spacer);
        scope_row.addArrangedSubview(&scope_sw);

        if let Some(sc) = scope_card.contentView() {
            sc.addSubview(&scope_row);
            scope_row
                .leadingAnchor()
                .constraintEqualToAnchor(&sc.leadingAnchor())
                .setActive(true);
            scope_row
                .trailingAnchor()
                .constraintEqualToAnchor(&sc.trailingAnchor())
                .setActive(true);
            scope_row
                .topAnchor()
                .constraintEqualToAnchor(&sc.topAnchor())
                .setActive(true);
            scope_row
                .bottomAnchor()
                .constraintEqualToAnchor(&sc.bottomAnchor())
                .setActive(true);
        }

        root_stack.addArrangedSubview(&scope_card);
        scope_card
            .widthAnchor()
            .constraintEqualToAnchor_constant(&root_stack.widthAnchor(), -32.0)
            .setActive(true);
    }

    vc.window.setContentView(Some(&root_stack));
    root_stack.layoutSubtreeIfNeeded();
    let fit = root_stack.fittingSize();
    vc.window.setContentSize(NSSize::new(420.0, fit.height));
}

fn mutate_columns<F: FnOnce(&mut Vec<ListColumnConfig>)>(
    dir: Option<PathBuf>,
    settings: &mut Settings,
    f: F,
) {
    if let Some(d) = dir
        && let Some(custom) = settings.folder_list_columns.get_mut(&d)
    {
        f(custom);
    } else {
        f(&mut settings.list_columns);
    }
}

pub fn open_native_visible_columns_window(
    current_dir: Option<PathBuf>,
    subtitle: String,
    cx: &mut App,
) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };

    let needs_channel = VC_SENDER.with(|cell| cell.borrow().is_none());
    if needs_channel {
        let (tx, rx) = async_channel::unbounded::<VisibleColumnsAction>();
        VC_SENDER.with(|cell| {
            *cell.borrow_mut() = Some(tx);
        });
        cx.spawn(async move |cx| {
            while let Ok(action) = rx.recv().await {
                let _ = cx.update(|cx| {
                    let dir = VC_WINDOW
                        .with(|cell| cell.borrow().as_ref().and_then(|vc| vc.current_dir.clone()));
                    let settings = &mut cx.global_mut::<AppState>().settings;
                    match action {
                        VisibleColumnsAction::MoveUp(idx) => {
                            mutate_columns(dir, settings, |cols| {
                                if idx > 0 && idx < cols.len() {
                                    cols.swap(idx, idx - 1);
                                }
                            });
                        }
                        VisibleColumnsAction::MoveDown(idx) => {
                            mutate_columns(dir, settings, |cols| {
                                if idx + 1 < cols.len() {
                                    cols.swap(idx, idx + 1);
                                }
                            });
                        }
                        VisibleColumnsAction::ToggleColumn(idx) => {
                            mutate_columns(dir, settings, |cols| {
                                if let Some(c) = cols.get_mut(idx) {
                                    c.visible = !c.visible;
                                }
                            });
                        }
                        VisibleColumnsAction::ToggleFolderOnly => {
                            if let Some(d) = dir {
                                if settings.folder_list_columns.contains_key(&d) {
                                    settings.folder_list_columns.remove(&d);
                                } else {
                                    let seed = settings.list_columns.clone();
                                    settings.folder_list_columns.insert(d, seed);
                                }
                            }
                        }
                    }
                    notify_all_windows_settings(cx);
                });
            }
        })
        .detach();
    }

    let settings = cx.global::<AppState>().settings.clone();
    VC_WINDOW.with(|cell| {
        let mut guard = cell.borrow_mut();
        let vc = guard.get_or_insert_with(|| {
            let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(420.0, 440.0));
            let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable;
            let window: Retained<NSWindow> = unsafe {
                let alloc: *mut AnyObject = msg_send![vc_window_class(), alloc];
                let raw: *mut NSWindow = msg_send![
                    alloc,
                    initWithContentRect: rect,
                    styleMask: style,
                    backing: NSBackingStoreType::Buffered,
                    defer: false
                ];
                Retained::from_raw(raw).expect("failed to create VisibleColumns NSWindow")
            };
            unsafe {
                window.setReleasedWhenClosed(false);
            }
            window.center();
            let target: Retained<AnyObject> = unsafe { msg_send![target_class(), new] };
            NativeVisibleColumnsWindow {
                window,
                target,
                current_dir: None,
                subtitle: String::new(),
            }
        });

        vc.current_dir = current_dir;
        vc.subtitle = subtitle;
        populate_window(vc, &settings, mtm);
        if vc.window.isMiniaturized() {
            vc.window.deminiaturize(None);
        }
        vc.window.makeKeyAndOrderFront(None);
    });
}

pub fn sync_visible_columns_window(settings: &Settings) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    VC_WINDOW.with(|cell| {
        if let Some(vc) = cell.borrow().as_ref()
            && vc.window.isVisible()
        {
            populate_window(vc, settings, mtm);
        }
    });
}
