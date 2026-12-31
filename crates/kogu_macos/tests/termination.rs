//! Checks that AppKit asks the method that `ask_before_quit` adds.
//!
//! AppKit needs the main thread, which the test harness of Rust does not offer.
//! The test therefore has its own `main`. It shows no window and no icon.

use std::{cell::Cell, process, rc::Rc};

use objc2::{
    MainThreadMarker, class, msg_send,
    rc::Retained,
    runtime::{AnyObject, ClassBuilder, Sel},
    sel,
};
use objc2_app_kit::NSApplication;

thread_local! {
    static ANSWERS: Cell<u32> = const { Cell::new(0) };
}

fn main() {
    let main_thread = MainThreadMarker::new().unwrap();
    // GPUI creates its delegate in the same way.
    let mut builder = ClassBuilder::new(c"GPUIApplicationDelegate", class!(NSResponder)).unwrap();
    // SAFETY: The function has the signature of `applicationWillTerminate:`.
    unsafe {
        builder.add_method(
            sel!(applicationWillTerminate:),
            will_terminate as extern "C-unwind" fn(_, _, _),
        );
    }
    let class = builder.register();

    let is_ready = Rc::new(Cell::new(false));
    let can_quit = is_ready.clone();
    assert!(kogu_macos::ask_before_quit(move || {
        ANSWERS.set(ANSWERS.get() + 1);
        can_quit.get()
    }));

    let app = NSApplication::sharedApplication(main_thread);
    // SAFETY: The class inherits `new` from `NSObject`. The delegate lives until the
    // end of the process.
    let delegate: Retained<AnyObject> = unsafe { msg_send![class, new] };
    // SAFETY: AppKit accepts every object as a delegate.
    let _: () = unsafe { msg_send![&*app, setDelegate: &*delegate] };

    app.terminate(None);
    assert_eq!(
        ANSWERS.get(),
        1,
        "the app continues after the first question"
    );
    is_ready.set(true);
    app.terminate(None);
    unreachable!("the app quits after the second question");
}

/// AppKit calls this method immediately before it ends the process with success.
/// It does so too if it did not ask.
extern "C-unwind" fn will_terminate(_: &AnyObject, _: Sel, _: *mut AnyObject) {
    let has_asked = ANSWERS.get() == 2;
    process::exit(if has_asked { 0 } else { 1 });
}
