use std::cell::RefCell;
use std::sync::OnceLock;

use gpui::App;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
use objc2::{MainThreadMarker, class, msg_send, sel};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSBackingStoreType, NSBox, NSBoxType, NSColor, NSControl, NSControlStateValueOff,
    NSControlStateValueOn, NSFont, NSLayoutAttribute, NSLayoutConstraintOrientation,
    NSLayoutPriorityDefaultLow, NSLayoutPriorityRequired, NSScrollView, NSSegmentSwitchTracking,
    NSSegmentedControl, NSStackView, NSStackViewDistribution, NSSwitch, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};

use crate::app_state::{AppState, notify_all_windows_settings};
use crate::config::{
    ClickPolicy, ColorScheme, DateFormat, QuickAccessItem, Settings, SortBy, ViewKind,
};
use crate::i18n::tr;

const TAG_STYLE: isize = 1;
const TAG_DEFAULT_VIEW: isize = 2;
const TAG_SHOW_THUMBNAILS: isize = 3;
const TAG_FOLDERS_FIRST: isize = 4;
const TAG_SHOW_HIDDEN: isize = 5;
const TAG_SORT_BY: isize = 6;
const TAG_CLICK_POLICY: isize = 7;
const TAG_DATE_FORMAT: isize = 8;
const TAG_RECURSIVE_SEARCH: isize = 9;
const TAG_LOCATION_ENTRY: isize = 10;
const TAG_CONFIRM_DELETE: isize = 11;
const TAG_QUICK_ACCESS_BASE: isize = 100;

#[derive(Debug, Clone, Copy)]
enum PrefAction {
    SetColorScheme(ColorScheme),
    SetDefaultView(ViewKind),
    SetShowThumbnails(bool),
    SetFoldersFirst(bool),
    SetShowHidden(bool),
    SetSortBy(SortBy),
    SetClickPolicy(ClickPolicy),
    SetDateFormat(DateFormat),
    SetRecursiveSearch(bool),
    SetAlwaysUseLocationEntry(bool),
    SetConfirmDeletePermanently(bool),
    SetQuickAccess(QuickAccessItem, bool),
}

struct NativePreferencesControls {
    window: Retained<NSWindow>,
    _target: Retained<AnyObject>,
    style_seg: Retained<NSSegmentedControl>,
    default_view_seg: Retained<NSSegmentedControl>,
    show_thumbs_switch: Retained<NSSwitch>,
    folders_first_switch: Retained<NSSwitch>,
    show_hidden_switch: Retained<NSSwitch>,
    sort_by_seg: Retained<NSSegmentedControl>,
    click_policy_seg: Retained<NSSegmentedControl>,
    date_format_seg: Retained<NSSegmentedControl>,
    recursive_search_switch: Retained<NSSwitch>,
    location_entry_switch: Retained<NSSwitch>,
    confirm_delete_switch: Retained<NSSwitch>,
    quick_access_switches: Vec<(QuickAccessItem, Retained<NSSwitch>)>,
}

thread_local! {
    static PREFS_WINDOW: RefCell<Option<NativePreferencesControls>> = const { RefCell::new(None) };
    static PREFS_SENDER: RefCell<Option<async_channel::Sender<PrefAction>>> = const { RefCell::new(None) };
}

static TARGET_CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
static WINDOW_CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
static FLIPPED_VIEW_CLASS: OnceLock<&'static AnyClass> = OnceLock::new();

fn target_class() -> &'static AnyClass {
    TARGET_CLASS.get_or_init(|| {
        let mut builder = ClassBuilder::new(c"FilesPreferencesTarget", class!(NSObject))
            .expect("FilesPreferencesTarget class already registered");
        unsafe {
            builder.add_method(
                sel!(controlChanged:),
                on_control_changed as extern "C" fn(_, Sel, *mut AnyObject),
            );
        }
        builder.register()
    })
}

fn prefs_window_class() -> &'static AnyClass {
    WINDOW_CLASS.get_or_init(|| {
        let mut builder = ClassBuilder::new(c"FilesPreferencesNSWindow", class!(NSWindow))
            .expect("FilesPreferencesNSWindow class already registered");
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

fn flipped_view_class() -> &'static AnyClass {
    FLIPPED_VIEW_CLASS.get_or_init(|| {
        let mut builder = ClassBuilder::new(c"FilesPreferencesFlippedView", class!(NSView))
            .expect("FilesPreferencesFlippedView class already registered");
        unsafe {
            builder.add_method(sel!(isFlipped), is_flipped as extern "C" fn(_, Sel) -> Bool);
        }
        builder.register()
    })
}

extern "C" fn is_flipped(_this: &AnyObject, _cmd: Sel) -> Bool {
    Bool::YES
}

extern "C" fn on_control_changed(_this: &AnyObject, _cmd: Sel, sender: *mut AnyObject) {
    if sender.is_null() {
        return;
    }
    let tag: isize = unsafe { msg_send![sender, tag] };
    let action = match tag {
        TAG_STYLE => {
            let idx: isize = unsafe { msg_send![sender, selectedSegment] };
            match idx {
                0 => Some(PrefAction::SetColorScheme(ColorScheme::System)),
                1 => Some(PrefAction::SetColorScheme(ColorScheme::Light)),
                2 => Some(PrefAction::SetColorScheme(ColorScheme::Dark)),
                _ => None,
            }
        }
        TAG_DEFAULT_VIEW => {
            let idx: isize = unsafe { msg_send![sender, selectedSegment] };
            match idx {
                0 => Some(PrefAction::SetDefaultView(ViewKind::Grid)),
                1 => Some(PrefAction::SetDefaultView(ViewKind::List)),
                _ => None,
            }
        }
        TAG_SHOW_THUMBNAILS => {
            let state: isize = unsafe { msg_send![sender, state] };
            Some(PrefAction::SetShowThumbnails(state == NSControlStateValueOn))
        }
        TAG_FOLDERS_FIRST => {
            let state: isize = unsafe { msg_send![sender, state] };
            Some(PrefAction::SetFoldersFirst(state == NSControlStateValueOn))
        }
        TAG_SHOW_HIDDEN => {
            let state: isize = unsafe { msg_send![sender, state] };
            Some(PrefAction::SetShowHidden(state == NSControlStateValueOn))
        }
        TAG_SORT_BY => {
            let idx: isize = unsafe { msg_send![sender, selectedSegment] };
            match idx {
                0 => Some(PrefAction::SetSortBy(SortBy::Name)),
                1 => Some(PrefAction::SetSortBy(SortBy::Size)),
                2 => Some(PrefAction::SetSortBy(SortBy::Type)),
                3 => Some(PrefAction::SetSortBy(SortBy::Modified)),
                _ => None,
            }
        }
        TAG_CLICK_POLICY => {
            let idx: isize = unsafe { msg_send![sender, selectedSegment] };
            match idx {
                0 => Some(PrefAction::SetClickPolicy(ClickPolicy::Single)),
                1 => Some(PrefAction::SetClickPolicy(ClickPolicy::Double)),
                _ => None,
            }
        }
        TAG_DATE_FORMAT => {
            let idx: isize = unsafe { msg_send![sender, selectedSegment] };
            match idx {
                0 => Some(PrefAction::SetDateFormat(DateFormat::Simple)),
                1 => Some(PrefAction::SetDateFormat(DateFormat::Detailed)),
                _ => None,
            }
        }
        TAG_RECURSIVE_SEARCH => {
            let state: isize = unsafe { msg_send![sender, state] };
            Some(PrefAction::SetRecursiveSearch(state == NSControlStateValueOn))
        }
        TAG_LOCATION_ENTRY => {
            let state: isize = unsafe { msg_send![sender, state] };
            Some(PrefAction::SetAlwaysUseLocationEntry(
                state == NSControlStateValueOn,
            ))
        }
        TAG_CONFIRM_DELETE => {
            let state: isize = unsafe { msg_send![sender, state] };
            Some(PrefAction::SetConfirmDeletePermanently(
                state == NSControlStateValueOn,
            ))
        }
        tag if tag >= TAG_QUICK_ACCESS_BASE => {
            let idx = (tag - TAG_QUICK_ACCESS_BASE) as usize;
            QuickAccessItem::ALL.get(idx).map(|&item| {
                let state: isize = unsafe { msg_send![sender, state] };
                PrefAction::SetQuickAccess(item, state == NSControlStateValueOn)
            })
        }
        _ => None,
    };

    if let Some(action) = action {
        PREFS_SENDER.with(|cell| {
            if let Some(tx) = cell.borrow().as_ref() {
                let _ = tx.try_send(action);
            }
        });
    }
}

fn apply_action(action: PrefAction, settings: &mut Settings) {
    match action {
        PrefAction::SetColorScheme(v) => settings.color_scheme = v,
        PrefAction::SetDefaultView(v) => settings.default_view = v,
        PrefAction::SetShowThumbnails(v) => settings.show_image_thumbnails = v,
        PrefAction::SetFoldersFirst(v) => settings.folders_first = v,
        PrefAction::SetShowHidden(v) => settings.show_hidden = v,
        PrefAction::SetSortBy(v) => settings.sort_by = v,
        PrefAction::SetClickPolicy(v) => settings.click_policy = v,
        PrefAction::SetDateFormat(v) => settings.date_format = v,
        PrefAction::SetRecursiveSearch(v) => settings.recursive_search = v,
        PrefAction::SetAlwaysUseLocationEntry(v) => settings.always_use_location_entry = v,
        PrefAction::SetConfirmDeletePermanently(v) => settings.confirm_delete_permanently = v,
        PrefAction::SetQuickAccess(item, visible) => {
            settings.quick_access.set_visible(item, visible);
        }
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

fn set_switch_state(sw: &NSSwitch, checked: bool) {
    sw.setState(if checked {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    });
}

fn sync_controls(controls: &NativePreferencesControls, settings: &Settings) {
    apply_window_appearance(&controls.window, settings.color_scheme);

    controls.style_seg.setSelectedSegment(match settings.color_scheme {
        ColorScheme::System => 0,
        ColorScheme::Light => 1,
        ColorScheme::Dark => 2,
    });
    controls.default_view_seg.setSelectedSegment(match settings.default_view {
        ViewKind::Grid => 0,
        ViewKind::List => 1,
    });
    set_switch_state(&controls.show_thumbs_switch, settings.show_image_thumbnails);

    set_switch_state(&controls.folders_first_switch, settings.folders_first);
    set_switch_state(&controls.show_hidden_switch, settings.show_hidden);
    controls.sort_by_seg.setSelectedSegment(match settings.sort_by {
        SortBy::Name => 0,
        SortBy::Size => 1,
        SortBy::Type => 2,
        SortBy::Modified => 3,
    });
    controls.click_policy_seg.setSelectedSegment(match settings.click_policy {
        ClickPolicy::Single => 0,
        ClickPolicy::Double => 1,
    });
    controls.date_format_seg.setSelectedSegment(match settings.date_format {
        DateFormat::Simple => 0,
        DateFormat::Detailed => 1,
    });

    set_switch_state(&controls.recursive_search_switch, settings.recursive_search);
    set_switch_state(&controls.location_entry_switch, settings.always_use_location_entry);
    set_switch_state(
        &controls.confirm_delete_switch,
        settings.confirm_delete_permanently,
    );
    for (item, sw) in &controls.quick_access_switches {
        set_switch_state(sw, settings.quick_access.is_visible(*item));
    }
}

fn make_switch(
    tag: isize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSSwitch> {
    let sw = NSSwitch::new(mtm);
    sw.setTag(tag);
    unsafe {
        sw.setTarget(Some(target));
        sw.setAction(Some(sel!(controlChanged:)));
    }
    sw.setContentHuggingPriority_forOrientation(
        NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );
    sw
}

fn make_segmented(
    labels: &[&str],
    tag: isize,
    target: &AnyObject,
    mtm: MainThreadMarker,
) -> Retained<NSSegmentedControl> {
    let ns_labels: Vec<Retained<NSString>> = labels.iter().map(|s| NSString::from_str(s)).collect();
    let refs: Vec<&NSString> = ns_labels.iter().map(|s| s.as_ref()).collect();
    let labels_array = NSArray::from_slice(&refs);
    let seg = unsafe {
        NSSegmentedControl::segmentedControlWithLabels_trackingMode_target_action(
            &labels_array,
            NSSegmentSwitchTracking::SelectOne,
            Some(target),
            Some(sel!(controlChanged:)),
            mtm,
        )
    };
    seg.setTag(tag);
    seg.setContentHuggingPriority_forOrientation(
        NSLayoutPriorityRequired,
        NSLayoutConstraintOrientation::Horizontal,
    );
    seg
}

fn make_label(text: &str, font: &NSFont, color: &NSColor, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
    label.setFont(Some(font));
    label.setTextColor(Some(color));
    label
}

fn make_row(
    title: &str,
    subtitle: Option<&str>,
    control: &NSControl,
    mtm: MainThreadMarker,
) -> Retained<NSStackView> {
    let row = NSStackView::new(mtm);
    row.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
    row.setAlignment(NSLayoutAttribute::CenterY);
    row.setSpacing(12.0);
    row.setEdgeInsets(NSEdgeInsets {
        top: 10.0,
        left: 14.0,
        bottom: 10.0,
        right: 14.0,
    });

    let text_col = NSStackView::new(mtm);
    text_col.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    text_col.setAlignment(NSLayoutAttribute::Leading);
    text_col.setSpacing(2.0);

    let title_font = NSFont::systemFontOfSize(13.0);
    let title_color = NSColor::labelColor();
    let title_label = make_label(title, &title_font, &title_color, mtm);
    title_label.setContentCompressionResistancePriority_forOrientation(
        NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    text_col.addArrangedSubview(&title_label);

    if let Some(sub) = subtitle {
        let sub_font = NSFont::systemFontOfSize(11.0);
        let sub_color = NSColor::secondaryLabelColor();
        let sub_label = make_label(sub, &sub_font, &sub_color, mtm);
        sub_label.setContentCompressionResistancePriority_forOrientation(
            NSLayoutPriorityDefaultLow,
            NSLayoutConstraintOrientation::Horizontal,
        );
        text_col.addArrangedSubview(&sub_label);
    }

    let spacer = NSView::new(mtm);
    spacer.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Horizontal);
    spacer.setContentCompressionResistancePriority_forOrientation(
        1.0,
        NSLayoutConstraintOrientation::Horizontal,
    );

    row.addArrangedSubview(&text_col);
    row.addArrangedSubview(&spacer);
    row.addArrangedSubview(control);
    row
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

fn make_section(title: &str, rows: &[Retained<NSStackView>], mtm: MainThreadMarker) -> Retained<NSStackView> {
    let section = NSStackView::new(mtm);
    section.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    section.setAlignment(NSLayoutAttribute::Leading);
    section.setSpacing(6.0);

    let header_container = NSView::new(mtm);
    header_container.setTranslatesAutoresizingMaskIntoConstraints(false);
    let header_font = NSFont::boldSystemFontOfSize(12.0);
    let header_color = NSColor::secondaryLabelColor();
    let header = make_label(title, &header_font, &header_color, mtm);
    header.setTranslatesAutoresizingMaskIntoConstraints(false);
    header_container.addSubview(&header);

    header.leadingAnchor()
        .constraintEqualToAnchor_constant(&header_container.leadingAnchor(), 4.0)
        .setActive(true);
    header.trailingAnchor()
        .constraintLessThanOrEqualToAnchor(&header_container.trailingAnchor())
        .setActive(true);
    header.topAnchor()
        .constraintEqualToAnchor(&header_container.topAnchor())
        .setActive(true);
    header.bottomAnchor()
        .constraintEqualToAnchor(&header_container.bottomAnchor())
        .setActive(true);

    let card = NSBox::new(mtm);
    card.setBoxType(NSBoxType::Primary);
    card.setContentViewMargins(NSSize::new(0.0, 0.0));
    card.setTitlePosition(objc2_app_kit::NSTitlePosition::NoTitle);
    card.setTranslatesAutoresizingMaskIntoConstraints(false);

    let card_stack = NSStackView::new(mtm);
    card_stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    card_stack.setAlignment(NSLayoutAttribute::Leading);
    card_stack.setDistribution(NSStackViewDistribution::Fill);
    card_stack.setSpacing(0.0);
    card_stack.setTranslatesAutoresizingMaskIntoConstraints(false);

    for (idx, row) in rows.iter().enumerate() {
        if idx > 0 {
            let sep = make_separator(mtm);
            card_stack.addArrangedSubview(&sep);
            let sw = sep.widthAnchor().constraintEqualToAnchor(&card_stack.widthAnchor());
            sw.setActive(true);
        }
        card_stack.addArrangedSubview(row);
        let rw = row.widthAnchor().constraintEqualToAnchor(&card_stack.widthAnchor());
        rw.setActive(true);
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

    section.addArrangedSubview(&header_container);
    section.addArrangedSubview(&card);

    let cw = card.widthAnchor().constraintEqualToAnchor(&section.widthAnchor());
    cw.setActive(true);

    section
}

fn build_native_preferences_window(
    settings: &Settings,
    mtm: MainThreadMarker,
) -> NativePreferencesControls {
    let rect = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(560.0, 580.0));
    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable;

    let window: Retained<NSWindow> = unsafe {
        let alloc: *mut AnyObject = msg_send![prefs_window_class(), alloc];
        let raw: *mut NSWindow = msg_send![
            alloc,
            initWithContentRect: rect,
            styleMask: style,
            backing: NSBackingStoreType::Buffered,
            defer: false
        ];
        Retained::from_raw(raw).expect("failed to create NSWindow")
    };
    window.setTitle(&NSString::from_str(tr("Preferences")));
    window.setMinSize(NSSize::new(480.0, 440.0));
    unsafe {
        window.setReleasedWhenClosed(false);
    }
    window.center();

    let target: Retained<AnyObject> = unsafe { msg_send![target_class(), new] };

    let style_seg = make_segmented(
        &[tr("System"), tr("Light"), tr("Dark")],
        TAG_STYLE,
        &target,
        mtm,
    );
    let default_view_seg = make_segmented(&[tr("Grid"), tr("List")], TAG_DEFAULT_VIEW, &target, mtm);
    let show_thumbs_switch = make_switch(TAG_SHOW_THUMBNAILS, &target, mtm);

    let folders_first_switch = make_switch(TAG_FOLDERS_FIRST, &target, mtm);
    let show_hidden_switch = make_switch(TAG_SHOW_HIDDEN, &target, mtm);
    let sort_by_seg = make_segmented(
        &[tr("Name"), tr("Size"), tr("Type"), tr("Modified")],
        TAG_SORT_BY,
        &target,
        mtm,
    );
    let click_policy_seg = make_segmented(
        &[tr("Single Click"), tr("Double Click")],
        TAG_CLICK_POLICY,
        &target,
        mtm,
    );
    let date_format_seg = make_segmented(
        &[tr("Simple"), tr("Detailed")],
        TAG_DATE_FORMAT,
        &target,
        mtm,
    );

    let recursive_search_switch = make_switch(TAG_RECURSIVE_SEARCH, &target, mtm);
    let location_entry_switch = make_switch(TAG_LOCATION_ENTRY, &target, mtm);
    let confirm_delete_switch = make_switch(TAG_CONFIRM_DELETE, &target, mtm);

    let appearance_section = make_section(
        tr("Appearance"),
        &[
            make_row(tr("Style"), None, &style_seg, mtm),
            make_row(tr("Default View"), None, &default_view_seg, mtm),
            make_row(
                tr("Show Thumbnails"),
                Some(tr("Preview image files directly in Grid View")),
                &show_thumbs_switch,
                mtm,
            ),
        ],
        mtm,
    );

    let general_section = make_section(
        tr("General"),
        &[
            make_row(tr("Sort Folders Before Files"), None, &folders_first_switch, mtm),
            make_row(tr("Show Hidden Files"), None, &show_hidden_switch, mtm),
            make_row(tr("Default Sort Order"), None, &sort_by_seg, mtm),
            make_row(tr("Action to Open Items"), None, &click_policy_seg, mtm),
            make_row(tr("Date and Time Format"), None, &date_format_seg, mtm),
        ],
        mtm,
    );

    let search_section = make_section(
        tr("Search and Behavior"),
        &[
            make_row(tr("Search in Subfolders"), None, &recursive_search_switch, mtm),
            make_row(
                tr("Always Use Location Entry"),
                Some(tr("Show editable path bar instead of breadcrumb buttons")),
                &location_entry_switch,
                mtm,
            ),
            make_row(
                tr("Confirm Permanent Deletion"),
                None,
                &confirm_delete_switch,
                mtm,
            ),
        ],
        mtm,
    );

    let mut quick_access_switches = Vec::with_capacity(QuickAccessItem::ALL.len());
    let mut quick_access_rows = Vec::with_capacity(QuickAccessItem::ALL.len());
    for (idx, &item) in QuickAccessItem::ALL.iter().enumerate() {
        let sw = make_switch(TAG_QUICK_ACCESS_BASE + idx as isize, &target, mtm);
        quick_access_rows.push(make_row(tr(item.label_key()), None, &sw, mtm));
        quick_access_switches.push((item, sw));
    }
    let quick_access_section = make_section(tr("Quick Access"), &quick_access_rows, mtm);

    let root_stack = NSStackView::new(mtm);
    root_stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    root_stack.setAlignment(NSLayoutAttribute::Leading);
    root_stack.setSpacing(18.0);
    root_stack.setEdgeInsets(NSEdgeInsets {
        top: 20.0,
        left: 20.0,
        bottom: 20.0,
        right: 20.0,
    });
    root_stack.setTranslatesAutoresizingMaskIntoConstraints(false);

    root_stack.addArrangedSubview(&appearance_section);
    root_stack.addArrangedSubview(&general_section);
    root_stack.addArrangedSubview(&search_section);
    root_stack.addArrangedSubview(&quick_access_section);

    for sec in [
        &appearance_section,
        &general_section,
        &search_section,
        &quick_access_section,
    ] {
        let w = sec.widthAnchor().constraintEqualToAnchor_constant(&root_stack.widthAnchor(), -40.0);
        w.setActive(true);
    }

    let doc_view: Retained<NSView> = unsafe { msg_send![flipped_view_class(), new] };
    doc_view.setTranslatesAutoresizingMaskIntoConstraints(false);
    doc_view.addSubview(&root_stack);
    root_stack
        .leadingAnchor()
        .constraintEqualToAnchor(&doc_view.leadingAnchor())
        .setActive(true);
    root_stack
        .trailingAnchor()
        .constraintEqualToAnchor(&doc_view.trailingAnchor())
        .setActive(true);
    root_stack
        .topAnchor()
        .constraintEqualToAnchor(&doc_view.topAnchor())
        .setActive(true);
    root_stack
        .bottomAnchor()
        .constraintEqualToAnchor(&doc_view.bottomAnchor())
        .setActive(true);

    let scroll = NSScrollView::new(mtm);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    scroll.setDrawsBackground(false);
    scroll.setBorderType(objc2_app_kit::NSBorderType::NoBorder);
    scroll.setTranslatesAutoresizingMaskIntoConstraints(false);
    scroll.setDocumentView(Some(&doc_view));

    let clip_view = scroll.contentView();
    doc_view
        .widthAnchor()
        .constraintEqualToAnchor(&clip_view.widthAnchor())
        .setActive(true);
    doc_view
        .topAnchor()
        .constraintEqualToAnchor(&clip_view.topAnchor())
        .setActive(true);
    doc_view
        .leadingAnchor()
        .constraintEqualToAnchor(&clip_view.leadingAnchor())
        .setActive(true);

    if let Some(content) = window.contentView() {
        content.addSubview(&scroll);
        scroll
            .leadingAnchor()
            .constraintEqualToAnchor(&content.leadingAnchor())
            .setActive(true);
        scroll
            .trailingAnchor()
            .constraintEqualToAnchor(&content.trailingAnchor())
            .setActive(true);
        scroll
            .topAnchor()
            .constraintEqualToAnchor(&content.topAnchor())
            .setActive(true);
        scroll
            .bottomAnchor()
            .constraintEqualToAnchor(&content.bottomAnchor())
            .setActive(true);
        content.layoutSubtreeIfNeeded();
        let fit = root_stack.fittingSize();
        window.setContentSize(NSSize::new(560.0, fit.height.clamp(440.0, 680.0)));
        window.center();
    }

    let controls = NativePreferencesControls {
        window,
        _target: target,
        style_seg,
        default_view_seg,
        show_thumbs_switch,
        folders_first_switch,
        show_hidden_switch,
        sort_by_seg,
        click_policy_seg,
        date_format_seg,
        recursive_search_switch,
        location_entry_switch,
        confirm_delete_switch,
        quick_access_switches,
    };
    sync_controls(&controls, settings);
    controls
}

pub fn open_native_preferences_window(cx: &mut App) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };

    let needs_channel = PREFS_SENDER.with(|cell| cell.borrow().is_none());
    if needs_channel {
        let (tx, rx) = async_channel::unbounded::<PrefAction>();
        PREFS_SENDER.with(|cell| {
            *cell.borrow_mut() = Some(tx);
        });
        cx.spawn(async move |cx| {
            while let Ok(action) = rx.recv().await {
                let _ = cx.update(|cx| {
                    apply_action(action, &mut cx.global_mut::<AppState>().settings);
                    notify_all_windows_settings(cx);
                });
            }
        })
        .detach();
    }

    let settings = cx.global::<AppState>().settings.clone();
    PREFS_WINDOW.with(|cell| {
        let mut guard = cell.borrow_mut();
        let controls = guard.get_or_insert_with(|| build_native_preferences_window(&settings, mtm));
        sync_controls(controls, &settings);
        if controls.window.isMiniaturized() {
            controls.window.deminiaturize(None);
        }
        controls.window.makeKeyAndOrderFront(None);
    });
}

pub fn sync_preferences_window(settings: &Settings) {
    PREFS_WINDOW.with(|cell| {
        if let Some(controls) = cell.borrow().as_ref() {
            sync_controls(controls, settings);
        }
    });
}
