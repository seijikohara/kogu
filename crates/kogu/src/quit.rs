//! The end of the app.
//!
//! ⌘Q, the command Quit of the Dock, and a logout all lead to `terminate:` of
//! AppKit. AppKit then asks [`QuitQuestion`]. The window has the answer, because it
//! knows the unfinished work. The app quits on its own after its window closed.

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{AnyWindowHandle, App, AsyncApp, Entity};

use crate::ui::Shell;

/// The question whether the app can quit now.
#[derive(Clone, Default)]
pub struct QuitQuestion {
    /// `None` means that the app has no window, so nothing can delay the end.
    window: Rc<RefCell<Option<Window>>>,
}

#[derive(Clone)]
struct Window {
    handle: AnyWindowHandle,
    shell: Entity<Shell>,
    app: AsyncApp,
}

impl QuitQuestion {
    /// Makes AppKit ask. The app must not run yet.
    pub fn install(&self) {
        let question = self.clone();
        if !kogu_macos::ask_before_quit(move || question.can_quit()) {
            log::error!("the app cannot ask before it quits");
        }
    }

    /// Asks the window from now on, and quits the app after the window closed.
    pub fn follow(&self, handle: AnyWindowHandle, shell: &Entity<Shell>, cx: &mut App) {
        *self.window.borrow_mut() = Some(Window {
            handle,
            shell: shell.clone(),
            app: cx.to_async(),
        });
        let window = self.window.clone();
        cx.on_window_closed(move |cx, _| {
            *window.borrow_mut() = None;
            // No command opens the window again. AppKit asks a second time.
            cx.quit();
        })
        .detach();
    }

    /// Returns whether the app can quit now. Otherwise the window asks the user.
    pub fn can_quit(&self) -> bool {
        let Some(mut window) = self.window.borrow().clone() else {
            return true;
        };
        let answer = window.handle.update(&mut window.app, |_, handle, cx| {
            window
                .shell
                .update(cx, |shell, cx| shell.can_quit(handle, cx))
        });
        // AppKit can ask while GPUI updates the app. No answer is a refusal, because
        // the user can have unfinished work.
        answer.unwrap_or_else(|error| {
            log::warn!("the app does not quit, because the window is busy: {error}");
            false
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_delegate_of_gpui_accepts_the_question() {
        assert!(kogu_macos::ask_before_quit(|| true));
    }
}
