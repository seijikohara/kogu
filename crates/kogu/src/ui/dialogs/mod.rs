//! Dialogs that ask for a decision or show information.

pub mod about;
pub mod keys;
pub mod settings;

use std::rc::Rc;

use gpui_kit::{
    App, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, RenderOnce,
    SharedString, Styled as _, Window,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::{DialogEntrance, DialogFooter, DialogId},
    },
    div, px, relative,
};
use kogu_ui::theme::BODY;

const WIDTH: f32 = 480.;
/// The space between a dialog and the edges of a narrow window.
const WINDOW_MARGIN: f32 = 32.;

/// Returns the width of a dialog that fits into the window.
pub fn dialog_width(width: f32, window: &Window) -> gpui_kit::Pixels {
    px(width).min(window.viewport_size().width - px(WINDOW_MARGIN))
}

/// Asks before an operation that the user cannot undo in the window. `button` is the verb
/// on the button that performs the operation.
///
/// The button "Cancel" has the first focus, and the Return key outside a button does
/// nothing.
pub fn confirm(
    title: impl Into<SharedString>,
    button: impl Into<SharedString>,
    explanation: impl Into<SharedString>,
    perform: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> DialogId {
    let (title, button, explanation) = (title.into(), button.into(), explanation.into());
    let (button_focus, cancel_focus) = (cx.focus_handle(), cx.focus_handle());
    let first = cancel_focus.clone();
    let perform = Rc::new(perform);
    let id = window.open_dialog(cx, move |dialog, window, _| {
        let perform = perform.clone();
        // The buttons have their own handlers. The wrappers of the library ignore the
        // keyboard, so Return on "Cancel" would perform the operation.
        let perform = Button::new("perform")
            .danger()
            .label(button.clone())
            .on_click(move |_, window, cx| {
                window.close_dialog(cx);
                perform(window, cx);
            });
        let cancel = Button::new("cancel")
            .outline()
            .label("Cancel")
            .on_click(|_, window, cx| window.close_dialog(cx));
        dialog
            .title(title.clone())
            .w(dialog_width(WIDTH, window))
            .entrance(DialogEntrance::FadeSlide)
            .child(Explanation(explanation.clone()))
            .on_ok(|_, _, _| false)
            .footer(
                DialogFooter::new()
                    .child(take_focus(cancel, &cancel_focus))
                    .child(take_focus(perform, &button_focus)),
            )
    });
    // The library would focus the first control.
    first.focus(window, cx);
    id
}

/// Lets a dialog give the first focus to a button.
///
/// The key that opened the dialog can still be down. Its release must not click the
/// button.
pub fn take_focus(button: Button, focus: &FocusHandle) -> Button {
    button
        .track_focus(focus)
        .capture_key_down(|event, window, _| {
            if event.is_held && matches!(event.keystroke.key.as_str(), "enter" | "space") {
                window.prevent_default();
            }
        })
}

/// A paragraph in a dialog.
#[derive(Clone, IntoElement)]
pub struct Explanation(pub SharedString);

impl RenderOnce for Explanation {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .text_size(BODY)
            .line_height(relative(1.5))
            .child(self.0)
    }
}
