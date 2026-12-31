//! All tools of the app in the window.

use std::sync::Arc;

use gpui_kit::{ClipboardItem, Image, ImageFormat, Role, test::TestQueryExt as _};
use kogu_tool::{Part, Trigger};

use super::*;

/// The tools that read an image, and the name of each on the start page.
const PICTURE_TOOLS: [(&str, &str); 2] = [("image", "Image"), ("qr-code", "QR Code")];
/// The text of the example for QR codes.
const CODE: &str = "https://example.com/menu?table=12";

impl Desk<'_> {
    /// Creates a QR code, and returns its picture.
    fn create_code(&mut self) -> Arc<[u8]> {
        self.open("qr-code");
        self.press("alt-cmd-e");
        let picture = self.result(|report| {
            report.parts.iter().find_map(|part| match part {
                Part::Picture(picture) => Some(picture.content.clone()),
                _ => None,
            })
        });
        picture.flatten().expect("the example has a picture")
    }

    fn copy_picture(&mut self, content: &[u8]) {
        let image = Image::from_bytes(ImageFormat::Png, content.to_vec());
        self.cx.write_to_clipboard(ClipboardItem::new_image(&image));
    }

    /// Clicks the row of a tool on the start page.
    fn open_row(&mut self, name: &str) {
        let start = format!("{name}: ");
        let row = self.start(|window, _| {
            (0..20_usize)
                .map_while(|position| window.try_find(("start-row", position)))
                .position(|row| row.label().is_some_and(|label| label.starts_with(&start)))
        });
        self.click(("start-row", row.expect("the page has a row for the tool")));
    }

    /// Checks that a tool shows the result for the picture of the QR code.
    fn shows_the_picture(&mut self, tool: &str, picture: &[u8]) {
        assert_eq!(self.tool(), Some(tool));
        assert_eq!(
            self.input().picture("source").map(|bytes| &**bytes),
            Some(picture)
        );
        let outcome = self.outcome();
        assert!(matches!(outcome, Outcome::Report(_)), "{tool}: {outcome:?}");
        if tool == "qr-code" {
            assert_eq!(self.text().as_deref(), Some(CODE));
        } else {
            assert_eq!(self.fact("Dimensions").as_deref(), Some("512 × 512"));
        }
    }
}

#[gpui_kit::test]
fn a_pasted_image_has_a_result(cx: &mut TestAppContext) {
    let mut desk = Desk::with(kogu::tools(), Values::default(), cx);
    let picture = desk.create_code();
    desk.copy_picture(&picture);
    for (id, name) in PICTURE_TOOLS {
        // The keys work on the start page and in a tool.
        for key in ["cmd-v", "shift-cmd-v"] {
            if key == "cmd-v" {
                desk.press("cmd-n");
            }
            desk.press(key);
            assert_eq!(desk.tool(), None);
            desk.open_row(name);
            desk.shows_the_picture(id, &picture);
        }
    }
}

#[gpui_kit::test]
fn an_image_of_a_result_goes_to_another_tool(cx: &mut TestAppContext) {
    let mut desk = Desk::with(kogu::tools(), Values::default(), cx);
    for (id, name) in PICTURE_TOOLS {
        let picture = desk.create_code();
        desk.act(|window, cx| window.within(("section", 0_usize)).click("use", cx));
        let has_tool = desk.start(|window, _| {
            let rows = window.find_all_by_role(Role::ListBoxOption);
            rows.iter().any(|row| row.label() == Some(name))
        });
        assert!(has_tool, "the list has no {name}");
        desk.act(|window, cx| window.input(name, cx));
        desk.press("enter");
        desk.shows_the_picture(id, &picture);
        desk.press("shift-cmd-backspace");
    }
}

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
