//! The question whether the app can quit now.
//!
//! The command Quit of the Dock and a logout send `terminate:` to the app, and
//! `App::quit` of GPUI does the same. AppKit then asks the delegate of the app.
//! The delegate of GPUI 0.3 has no answer, so the app quits immediately. This
//! module adds the missing method to the class of the delegate.
//!
//! The module contains no part of the app. Other apps with GPUI can copy the file.

use std::{cell::OnceCell, ffi::CStr, mem, ptr};

use objc2::{
    ffi::class_addMethod,
    runtime::{AnyClass, AnyObject, Imp, Sel},
    sel,
};
use objc2_app_kit::NSApplicationTerminateReply;

/// GPUI registers this class before `main`.
const DELEGATE_CLASS: &CStr = c"GPUIApplicationDelegate";
/// The types of the method: it returns an `NSUInteger`, and receives the delegate,
/// the selector, and the app.
const METHOD_TYPES: &CStr = c"Q@:@";

type CanQuit = Box<dyn Fn() -> bool>;
type ShouldTerminate =
    extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject) -> NSApplicationTerminateReply;

thread_local! {
    /// AppKit asks on the main thread.
    static CAN_QUIT: OnceCell<CanQuit> = const { OnceCell::new() };
}

/// Calls `can_quit` before each end of the app.
///
/// The app quits immediately if `can_quit` returns `true`. Otherwise it continues,
/// and a logout stops. The app must then quit on its own when it is ready. That
/// calls `can_quit` again.
///
/// AppKit calls `can_quit` from its event loop. The closure must not panic if GPUI
/// updates the app at that moment. `AnyWindowHandle::update` with an `AsyncApp`
/// returns an error then.
///
/// Call this function once, on the main thread, before the app starts to run. It
/// returns `false` if the app cannot ask, for example because the class of the
/// delegate has another name or its own answer.
#[must_use]
pub fn ask_before_quit(can_quit: impl Fn() -> bool + 'static) -> bool {
    let is_first = CAN_QUIT.with(|question| question.set(Box::new(can_quit)).is_ok());
    is_first && AnyClass::get(DELEGATE_CLASS).is_some_and(add_method)
}

/// Adds the answer to a class. Returns `false` if the class has an own answer.
fn add_method(class: &AnyClass) -> bool {
    // SAFETY: Both types are pointers to a function with the same calling convention.
    // The runtime calls the function with the arguments in `METHOD_TYPES`.
    let method = unsafe { mem::transmute::<ShouldTerminate, Imp>(should_terminate) };
    // SAFETY: The runtime accepts new methods for a registered class. `METHOD_TYPES`
    // describes the signature of the function, and ends with a null character.
    let is_added = unsafe {
        class_addMethod(
            ptr::from_ref(class).cast_mut(),
            sel!(applicationShouldTerminate:),
            method,
            METHOD_TYPES.as_ptr(),
        )
    };
    is_added.as_bool()
}

extern "C-unwind" fn should_terminate(
    _: *mut AnyObject,
    _: Sel,
    _: *mut AnyObject,
) -> NSApplicationTerminateReply {
    let can_quit = CAN_QUIT.with(|question| question.get().is_none_or(|can_quit| can_quit()));
    if can_quit {
        NSApplicationTerminateReply::TerminateNow
    } else {
        // `TerminateLater` would keep AppKit in a loop that waits for the answer.
        NSApplicationTerminateReply::TerminateCancel
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    use objc2::{class, msg_send, rc::Retained, runtime::ClassBuilder};

    use super::*;

    #[test]
    fn a_registered_class_gets_the_answer_once() {
        let class = ClassBuilder::new(c"KoguTestDelegate", class!(NSObject))
            .unwrap()
            .register();
        assert!(add_method(class));
        assert!(!add_method(class), "the class keeps its own answer");
    }

    #[test]
    fn the_closure_decides_every_time() {
        let class = ClassBuilder::new(DELEGATE_CLASS, class!(NSObject))
            .unwrap()
            .register();
        let is_ready = Rc::new(Cell::new(false));
        let can_quit = is_ready.clone();
        assert!(ask_before_quit(move || can_quit.get()));
        assert!(!ask_before_quit(|| true), "the first closure stays");

        // SAFETY: The class inherits `new` from `NSObject`.
        let delegate: Retained<AnyObject> = unsafe { msg_send![class, new] };
        let ask = || -> NSApplicationTerminateReply {
            let app: Option<&AnyObject> = None;
            // SAFETY: `add_method` gave the method this signature.
            unsafe { msg_send![&*delegate, applicationShouldTerminate: app] }
        };
        assert_eq!(ask(), NSApplicationTerminateReply::TerminateCancel);
        is_ready.set(true);
        assert_eq!(ask(), NSApplicationTerminateReply::TerminateNow);
    }
}
