mod imp {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::sync::OnceLock;

    use gpui::Window;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, AnyProtocol, Bool, ClassBuilder, Sel};
    use objc2::{class, msg_send, sel};
    use objc2_app_kit::{NSResponder, NSView, NSWindow};
    use objc2_foundation::{NSInteger, NSString, NSURL};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    #[link(name = "QuickLookUI", kind = "framework")]
    unsafe extern "C" {}

    thread_local! {
        static PREVIEW_ITEMS: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
        static STEP_TX: RefCell<Option<async_channel::Sender<isize>>> = const { RefCell::new(None) };
        static RESPONDERS: RefCell<Vec<(usize, Retained<NSResponder>)>> = const { RefCell::new(Vec::new()) };
    }

    static RESPONDER_CLASS: OnceLock<&'static AnyClass> = OnceLock::new();

    fn responder_class() -> &'static AnyClass {
        RESPONDER_CLASS.get_or_init(|| {
            let mut builder = ClassBuilder::new(c"FilesQuickLookResponder", class!(NSResponder))
                .expect("FilesQuickLookResponder class already registered");

            if let Some(proto) = AnyProtocol::get(c"QLPreviewPanelDataSource") {
                builder.add_protocol(proto);
            }
            if let Some(proto) = AnyProtocol::get(c"QLPreviewPanelDelegate") {
                builder.add_protocol(proto);
            }

            unsafe {
                builder.add_method(
                    sel!(acceptsPreviewPanelControl:),
                    accepts_preview_panel_control
                        as extern "C" fn(_, Sel, *mut AnyObject) -> Bool,
                );
                builder.add_method(
                    sel!(beginPreviewPanelControl:),
                    begin_preview_panel_control as extern "C" fn(_, Sel, *mut AnyObject),
                );
                builder.add_method(
                    sel!(endPreviewPanelControl:),
                    end_preview_panel_control as extern "C" fn(_, Sel, *mut AnyObject),
                );
                builder.add_method(
                    sel!(numberOfPreviewItemsInPreviewPanel:),
                    number_of_preview_items
                        as extern "C" fn(_, Sel, *mut AnyObject) -> NSInteger,
                );
                builder.add_method(
                    sel!(previewPanel:previewItemAtIndex:),
                    preview_item_at_index
                        as extern "C" fn(_, Sel, *mut AnyObject, NSInteger) -> *mut AnyObject,
                );
                builder.add_method(
                    sel!(previewPanel:handleEvent:),
                    handle_event
                        as extern "C" fn(_, Sel, *mut AnyObject, *mut AnyObject) -> Bool,
                );
            }

            builder.register()
        })
    }

    extern "C" fn accepts_preview_panel_control(
        _this: &AnyObject,
        _cmd: Sel,
        _panel: *mut AnyObject,
    ) -> Bool {
        Bool::YES
    }

    extern "C" fn begin_preview_panel_control(
        this: &AnyObject,
        _cmd: Sel,
        panel: *mut AnyObject,
    ) {
        if panel.is_null() {
            return;
        }
        unsafe {
            let _: () = msg_send![panel, setDataSource: this];
            let _: () = msg_send![panel, setDelegate: this];
        }
    }

    extern "C" fn end_preview_panel_control(
        _this: &AnyObject,
        _cmd: Sel,
        panel: *mut AnyObject,
    ) {
        if panel.is_null() {
            return;
        }
        unsafe {
            let nil: *mut AnyObject = std::ptr::null_mut();
            let _: () = msg_send![panel, setDataSource: nil];
            let _: () = msg_send![panel, setDelegate: nil];
        }
    }

    extern "C" fn number_of_preview_items(
        _this: &AnyObject,
        _cmd: Sel,
        _panel: *mut AnyObject,
    ) -> NSInteger {
        PREVIEW_ITEMS.with(|cell| cell.borrow().len() as NSInteger)
    }

    extern "C" fn preview_item_at_index(
        _this: &AnyObject,
        _cmd: Sel,
        _panel: *mut AnyObject,
        index: NSInteger,
    ) -> *mut AnyObject {
        if index < 0 {
            return std::ptr::null_mut();
        }
        PREVIEW_ITEMS.with(|cell| {
            let items = cell.borrow();
            let Some(path) = items.get(index as usize) else {
                return std::ptr::null_mut();
            };
            let ns_str = NSString::from_str(&path.to_string_lossy());
            let url = NSURL::fileURLWithPath(&ns_str);
            Retained::autorelease_return(url).cast()
        })
    }

    extern "C" fn handle_event(
        _this: &AnyObject,
        _cmd: Sel,
        _panel: *mut AnyObject,
        event: *mut AnyObject,
    ) -> Bool {
        if event.is_null() {
            return Bool::NO;
        }
        unsafe {
            // NSEventTypeKeyDown = 10
            let ev_type: usize = msg_send![event, type];
            if ev_type != 10 {
                return Bool::NO;
            }
            let key_code: u16 = msg_send![event, keyCode];
            let delta = match key_code {
                123 | 126 => Some(-1), // Left / Up
                124 | 125 => Some(1),  // Right / Down
                _ => None,
            };
            if let Some(d) = delta {
                STEP_TX.with(|cell| {
                    if let Some(tx) = cell.borrow().as_ref() {
                        let _ = tx.try_send(d);
                    }
                });
                return Bool::YES;
            }
            Bool::NO
        }
    }

    fn ensure_window_responder(window: &Window) {
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
            return;
        };
        // SAFETY: AppKitWindowHandle.ns_view points to a valid NSView on the main thread.
        let ns_view = unsafe { appkit.ns_view.cast::<NSView>().as_ref() };
        let Some(ns_window) = ns_view.window() else {
            return;
        };
        let cls = responder_class();
        let current_next = unsafe { ns_window.nextResponder() };
        let already_installed = current_next
            .as_deref()
            .is_some_and(|r| unsafe { msg_send![r, isKindOfClass: cls] });
        if already_installed {
            return;
        }

        let responder: Retained<NSResponder> = unsafe { msg_send![cls, new] };
        unsafe {
            responder.setNextResponder(current_next.as_deref());
            ns_window.setNextResponder(Some(&responder));
        }

        let win_key = Retained::as_ptr(&ns_window) as *const NSWindow as usize;
        RESPONDERS.with(|cell| {
            let mut list = cell.borrow_mut();
            list.retain(|(k, _)| *k != win_key);
            list.push((win_key, responder));
        });
    }

    fn shared_panel_if_exists() -> Option<*mut AnyObject> {
        let cls = AnyClass::get(c"QLPreviewPanel")?;
        let exists: Bool = unsafe { msg_send![cls, sharedPreviewPanelExists] };
        if exists.as_bool() {
            let panel: *mut AnyObject = unsafe { msg_send![cls, sharedPreviewPanel] };
            (!panel.is_null()).then_some(panel)
        } else {
            None
        }
    }

    pub fn is_visible() -> bool {
        let Some(panel) = shared_panel_if_exists() else {
            return false;
        };
        let visible: Bool = unsafe { msg_send![panel, isVisible] };
        visible.as_bool()
    }

    pub fn toggle(
        window: &Window,
        paths: &[PathBuf],
        step_tx: &async_channel::Sender<isize>,
    ) {
        ensure_window_responder(window);
        if is_visible() {
            if let Some(panel) = shared_panel_if_exists() {
                unsafe {
                    let nil: *mut AnyObject = std::ptr::null_mut();
                    let _: () = msg_send![panel, orderOut: nil];
                }
            }
            return;
        }
        if paths.is_empty() {
            return;
        }

        PREVIEW_ITEMS.with(|cell| {
            *cell.borrow_mut() = paths.to_vec();
        });
        STEP_TX.with(|cell| {
            *cell.borrow_mut() = Some(step_tx.clone());
        });

        let Some(cls) = AnyClass::get(c"QLPreviewPanel") else {
            return;
        };
        unsafe {
            let panel: *mut AnyObject = msg_send![cls, sharedPreviewPanel];
            if panel.is_null() {
                return;
            }
            let nil: *mut AnyObject = std::ptr::null_mut();
            let _: () = msg_send![panel, makeKeyAndOrderFront: nil];
            let _: () = msg_send![panel, updateController];
            let _: () = msg_send![panel, reloadData];
            let _: () = msg_send![panel, setCurrentPreviewItemIndex: 0 as NSInteger];
        }
    }

    pub fn update_if_visible(paths: &[PathBuf], step_tx: Option<&async_channel::Sender<isize>>) {
        let Some(panel) = shared_panel_if_exists() else {
            return;
        };
        let visible: Bool = unsafe { msg_send![panel, isVisible] };
        if !visible.as_bool() {
            return;
        }
        if paths.is_empty() {
            unsafe {
                let nil: *mut AnyObject = std::ptr::null_mut();
                let _: () = msg_send![panel, orderOut: nil];
            }
            return;
        }

        PREVIEW_ITEMS.with(|cell| {
            *cell.borrow_mut() = paths.to_vec();
        });
        if let Some(tx) = step_tx {
            STEP_TX.with(|cell| {
                *cell.borrow_mut() = Some(tx.clone());
            });
        }
        unsafe {
            let _: () = msg_send![panel, updateController];
            let _: () = msg_send![panel, reloadData];
            let _: () = msg_send![panel, setCurrentPreviewItemIndex: 0 as NSInteger];
        }
    }
}

pub use imp::{is_visible, toggle, update_if_visible};
