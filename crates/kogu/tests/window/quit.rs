//! The end of the app with changes that are not on the disk.

use kogu::quit::QuitQuestion;

use super::*;

impl Desk<'_> {
    /// Returns the question of AppKit before the app quits.
    pub fn question(&mut self) -> QuitQuestion {
        let question = QuitQuestion::default();
        let (window, shell) = (self.window, self.shell.clone());
        self.cx.update(|cx| question.follow(window, &shell, cx));
        question
    }

    pub fn has_window(&mut self) -> bool {
        !self.cx.windows().is_empty()
    }
}

#[gpui_kit::test]
fn the_app_quits_at_once_without_unsaved_changes(cx: &mut TestAppContext) {
    assert!(QuitQuestion::default().can_quit(), "there is no window");
    let mut desk = Desk::new(cx);
    let question = desk.question();
    desk.open("letters");
    desk.fill("source", "the input is not a change");
    desk.shell(|shell, _, _| {
        shell.set_unsaved("letters", Some("One change.".to_owned()));
        shell.set_unsaved("letters", None);
    });
    assert!(question.can_quit());
    assert!(!desk.has_dialog());
}

#[gpui_kit::test]
fn the_app_asks_once_before_it_discards_changes(cx: &mut TestAppContext) {
    let mut desk = Desk::new(cx);
    let question = desk.question();
    let loss = "The file data.bin has changes.".to_owned();
    desk.shell(|shell, _, _| shell.set_unsaved("letters", Some(loss)));
    assert!(!question.can_quit());
    assert!(!question.can_quit());
    assert!(desk.has_dialog());
    // The first focus is on "Cancel", so a key by mistake keeps the changes.
    desk.press("enter");
    assert!(
        !desk.has_dialog(),
        "the second request opens no second question"
    );
    assert!(desk.has_window());

    // The keys lead to the same question.
    desk.press("cmd-w");
    desk.act(|window, cx| window.click("perform", cx));
    assert!(!desk.has_window());
    assert!(question.can_quit(), "the app must not ask a closed window");
}
