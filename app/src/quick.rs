//! Quick Look, macOS's own window that shows what is in a file. It is only loaded when someone asks for it.
use crate::kit::{mtm, s};
use crate::sys;
use crate::util::guard;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject, NSObjectProtocol};
use objc2::{define_class, msg_send, MainThreadOnly};
use objc2_app_kit::{NSEvent, NSEventType};
use objc2_foundation::{NSInteger, NSURL};
use std::cell::{OnceCell, RefCell};

thread_local! {
    static SHOWN: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
    static FEED: OnceCell<Retained<Feed>> = const { OnceCell::new() };
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "EgretFeed"]
    struct Feed;

    unsafe impl NSObjectProtocol for Feed {}

    impl Feed {
        #[unsafe(method(numberOfPreviewItemsInPreviewPanel:))]
        fn many(&self, _p: Option<&AnyObject>) -> NSInteger {
            SHOWN.with(|v| v.borrow().len()) as NSInteger
        }
        #[unsafe(method_id(previewPanel:previewItemAtIndex:))]
        fn item(&self, _p: Option<&AnyObject>, n: NSInteger) -> Option<Retained<NSURL>> {
            guard("Quick Look", || SHOWN.with(|v| v.borrow().get(n.max(0) as usize).map(|p| NSURL::fileURLWithPath(&s(p))))).flatten()
        }
        /// The arrows go on moving through the list behind it.
        #[unsafe(method(previewPanel:handleEvent:))]
        fn event(&self, _p: Option<&AnyObject>, e: &NSEvent) -> bool {
            guard("Quick Look", || e.r#type() == NSEventType::KeyDown && [125, 126].contains(&e.keyCode()) && crate::window::pass_key(e)).unwrap_or(false)
        }
    }
);

fn feed() -> Retained<Feed> {
    FEED.with(|f| {
        f.get_or_init(|| {
            let v = Feed::alloc(mtm()).set_ivars(());
            unsafe { msg_send![super(v), init] }
        })
        .clone()
    })
}

fn panel(make: bool) -> Option<Retained<AnyObject>> {
    if make {
        sys::load("/System/Library/Frameworks/Quartz.framework/Quartz");
    }
    let c = AnyClass::get(c"QLPreviewPanel")?;
    let there: bool = unsafe { msg_send![c, sharedPreviewPanelExists] };
    if !there && !make {
        return None;
    }
    unsafe { msg_send![c, sharedPreviewPanel] }
}

pub fn is_open() -> bool {
    panel(false).is_some_and(|p| unsafe { msg_send![&*p, isVisible] })
}

/// Opens it on these, or closes it when it is open.
pub fn toggle(places: Vec<String>) {
    let Some(p) = panel(true) else { return };
    if is_open() {
        let _: () = unsafe { msg_send![&*p, orderOut: None::<&AnyObject>] };
        return;
    }
    SHOWN.with(|v| *v.borrow_mut() = places);
    let _: () = unsafe { msg_send![&*p, makeKeyAndOrderFront: None::<&AnyObject>] };
}
/// Something else was picked while it is open.
pub fn follow(places: Vec<String>) {
    if places.is_empty() || !is_open() || SHOWN.with(|v| *v.borrow() == places) {
        return;
    }
    SHOWN.with(|v| *v.borrow_mut() = places);
    if let Some(p) = panel(false) {
        let _: () = unsafe { msg_send![&*p, reloadData] };
    }
}

pub fn begin(p: Option<&AnyObject>) {
    if let Some(p) = p {
        let f = feed();
        unsafe {
            let _: () = msg_send![p, setDataSource: &*f];
            let _: () = msg_send![p, setDelegate: &*f];
        }
    }
}
pub fn end(p: Option<&AnyObject>) {
    if let Some(p) = p {
        unsafe {
            let _: () = msg_send![p, setDataSource: None::<&AnyObject>];
            let _: () = msg_send![p, setDelegate: None::<&AnyObject>];
        }
    }
}
