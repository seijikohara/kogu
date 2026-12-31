//! All tools of the app in the window.

use kogu_tool::Trigger;

use super::*;

#[gpui_kit::test]
fn every_tool_opens_and_shows_the_examples_of_its_modes(cx: &mut TestAppContext) {
    let ids: Vec<_> = kogu::tools().iter().map(|tool| tool.info().id).collect();
    let mut desk = Desk::with(kogu::tools(), Values::default(), cx);
    for id in ids {
        desk.open(id);
        assert_eq!(desk.tool(), Some(id));
        let page = desk.page();
        let modes = desk.cx.update(|cx| page.read(cx).tool().modes().len());
        for _ in 0..modes.max(1) {
            let runs = desk.cx.update(|cx| {
                let page = page.read(cx);
                let runs_alone = matches!(page.trigger(), Trigger::Live | Trigger::Again { .. });
                page.has_example() && runs_alone
            });
            if runs {
                desk.press("alt-cmd-e");
                let outcome = desk.outcome();
                let mode = desk.input().mode();
                assert!(
                    matches!(outcome, Outcome::Report(_)),
                    "{id} {mode}: {outcome:?}"
                );
            }
            desk.press("ctrl-tab");
        }
        desk.press("shift-cmd-backspace");
    }
}
