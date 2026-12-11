//! macOS delivers `a11y://` links and Finder file opens as Apple events (`GURL`/`GURL` and
//! `aevt`/`odoc`), not as arguments, and winit does not surface them. A small Objective-C object
//! registered with `NSAppleEventManager` receives them instead and queues them in
//! `instance::push`; the UI drains that queue every frame. [`register`] is safe to call early
//! (events that arrive before the window exists wait in the queue) and again once the app has
//! launched, because Cocoa installs its own handlers while launching and replaces ours.

use crate::instance::{self, Open};
use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{declare_class, msg_send, msg_send_id, mutability, sel, ClassType, DeclaredClass};
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager};
use std::cell::RefCell;

/// `kInternetEventClass` and `kAEGetURL` are both 'GURL'.
const GURL: u32 = u32::from_be_bytes(*b"GURL");
/// `kCoreEventClass` 'aevt' and `kAEOpenDocuments` 'odoc'.
const AEVT: u32 = u32::from_be_bytes(*b"aevt");
const ODOC: u32 = u32::from_be_bytes(*b"odoc");
/// `keyDirectObject` '----' and `typeFileURL` 'furl'.
const KEY_DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
const TYPE_FILE_URL: u32 = u32::from_be_bytes(*b"furl");

declare_class!(
    struct AppleEventHandler;

    unsafe impl ClassType for AppleEventHandler {
        type Super = NSObject;
        type Mutability = mutability::InteriorMutable;
        const NAME: &'static str = "A11yAppleEventHandler";
    }

    impl DeclaredClass for AppleEventHandler {}

    unsafe impl AppleEventHandler {
        #[method(handleURL:withReplyEvent:)]
        fn handle_url(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            if let Some(url) = direct_object(event).and_then(|d| unsafe { d.stringValue() }) {
                instance::push(Open::Link(url.to_string()));
            }
        }

        #[method(handleOpenDocuments:withReplyEvent:)]
        fn handle_open_documents(&self, event: &NSAppleEventDescriptor, _reply: &NSAppleEventDescriptor) {
            let Some(list) = direct_object(event) else { return };
            // the items of a list are 1-based
            for i in 1..=unsafe { list.numberOfItems() } {
                let item = unsafe { list.descriptorAtIndex(i) };
                if let Some(path) = item.and_then(|d| file_path(&d)) {
                    instance::push(Open::File(path));
                }
            }
        }
    }
);

fn direct_object(event: &NSAppleEventDescriptor) -> Option<Retained<NSAppleEventDescriptor>> {
    unsafe { msg_send_id![event, paramDescriptorForKeyword: KEY_DIRECT_OBJECT] }
}

/// The path of a file item (an alias or file reference in the event), through its file URL.
fn file_path(item: &NSAppleEventDescriptor) -> Option<std::path::PathBuf> {
    let url: Option<Retained<NSAppleEventDescriptor>> = unsafe { msg_send_id![item, coerceToDescriptorType: TYPE_FILE_URL] };
    let url = url?;
    let data = unsafe { url.data() };
    let text = std::str::from_utf8(data.bytes()).ok()?.trim_end_matches('\0');
    url::Url::parse(text).ok()?.to_file_path().ok()
}

thread_local! {
    // The manager does not retain its handler, so keep it for the life of the main thread.
    static HANDLER: RefCell<Option<Retained<AppleEventHandler>>> = const { RefCell::new(None) };
}

/// Registers the handlers for links and Finder opens. Main thread only (both callers are).
pub fn register() {
    HANDLER.with(|slot| {
        let mut slot = slot.borrow_mut();
        let handler = slot.get_or_insert_with(|| {
            let this = AppleEventHandler::alloc().set_ivars(());
            unsafe { msg_send_id![super(this), init] }
        });
        unsafe {
            let manager = NSAppleEventManager::sharedAppleEventManager();
            let _: () = msg_send![&*manager, setEventHandler: &**handler, andSelector: sel!(handleURL:withReplyEvent:), forEventClass: GURL, andEventID: GURL];
            let _: () =
                msg_send![&*manager, setEventHandler: &**handler, andSelector: sel!(handleOpenDocuments:withReplyEvent:), forEventClass: AEVT, andEventID: ODOC];
        }
    });
}

/// Disable AppKit's own background dragging on the actual created window.
/// The winit builder only sends the setter when its flag is true; false alone
/// does not override a native window's existing value. Call on the main thread.
pub fn configure_tab_dragging(cc: &eframe::CreationContext<'_>) -> Result<(), String> {
    use objc2::runtime::{AnyObject, Bool};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = cc.window_handle().map_err(|error| error.to_string())?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return Err("No AppKit window handle".into()) };
    // The borrowed handle keeps the NSView alive for this call; CreationContext
    // is invoked on AppKit's main thread. Do not retain or store these pointers.
    unsafe {
        let view = handle.ns_view.as_ptr().cast::<AnyObject>();
        let window: *mut AnyObject = msg_send![view, window];
        if window.is_null() {
            return Err("The content view has no window".into());
        }
        let _: () = msg_send![window, setMovable: Bool::NO];
        let before: Bool = msg_send![window, isMovableByWindowBackground];
        let _: () = msg_send![window, setMovableByWindowBackground: Bool::NO];
        let after: Bool = msg_send![window, isMovableByWindowBackground];
        eprintln!("A11y native tab drag guard v2: region-controlled movement; background {} -> {}", before.as_bool(), after.as_bool());
        if after.as_bool() {
            return Err("AppKit background dragging remains enabled".into());
        }
    }
    Ok(())
}

/// AppKit also has title-bar dragging independent of background dragging. Gate
/// native movement to the empty title-bar region identified by the editor.
pub fn set_native_window_dragging(frame: &eframe::Frame, allowed: bool) {
    use objc2::runtime::{AnyObject, Bool};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = frame.window_handle() else { return };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return };
    // Frame UI callbacks run on the main thread and the borrowed handle remains
    // valid for the call. No pointers escape this scope.
    unsafe {
        let view = handle.ns_view.as_ptr().cast::<AnyObject>();
        let window: *mut AnyObject = msg_send![view, window];
        if window.is_null() {
            return;
        }
        let current: Bool = msg_send![window, isMovable];
        if current.as_bool() != allowed {
            let _: () = msg_send![window, setMovable: Bool::new(allowed)];
        }
    }
}
