//! Formatted Markdown texts.

use gpui_kit::{
    Pixels, Point, TestAppContext, component::Theme, point, px, test::TestEventExt as _,
    test::TestWindowExt as _,
};
use kogu_report::ReportEvent;
use kogu_tool::{Clipping, Language, Part, Report, Text};

use crate::Desk;

const MARKDOWN: (&str, usize) = ("section", 0);
/// The tool gives at most 1 MB to the view. The parser needs half a minute for 1 MB in a
/// build for tests.
const LARGE: usize = 200_000;

fn report(content: &str) -> Report {
    Report::new().with(Part::Markdown(content.to_owned()))
}

/// Returns a place in the first character of a drawn text.
fn place(desk: &mut Desk, content: &str) -> Point<Pixels> {
    let texts = desk.act(|window, _| gpui_kit::base::test_support::texts(window));
    let text = texts.iter().find(|text| text.text() == content);
    let bounds = text.expect("the text is visible").bounds();
    point(bounds.left() + px(4.), bounds.center().y)
}

#[gpui_kit::test]
fn a_document_has_formatted_blocks(cx: &mut TestAppContext) {
    let mut desk = Desk::with(report("# Lantern\n\nA **paper** lantern.\n\n- one\n"), cx);
    assert!(desk.has_text("Lantern"));
    assert!(desk.has_text("A paper lantern."));
    assert!(!desk.has_text("**") && !desk.has_text("# "));
    desk.show(report("Another text"));
    assert!(desk.has_text("Another text") && !desk.has_text("Lantern"));
}

#[gpui_kit::test]
fn a_short_cell_is_one_line_with_a_large_text(cx: &mut TestAppContext) {
    let size = px(22.);
    let mut desk = Desk::with(
        report("| Name | Size |\n| --- | --- |\n| Small | 1 |\n"),
        cx,
    );
    desk.act(|_, cx| Theme::update(cx, |theme| theme.font_size = size));
    let texts = desk.act(|window, _| gpui_kit::base::test_support::texts(window));
    for cell in ["Name", "Small"] {
        let text = texts.iter().find(|text| text.text() == cell).unwrap();
        let height = text.bounds().size.height;
        assert!(height < size * 2., "{cell}: {height}");
    }
}

#[gpui_kit::test]
fn all_texts_follow_the_text_size(cx: &mut TestAppContext) {
    let content = "# Title\n\nA text\n\n```\nlet lantern = 1;\n```\n\n| Cell |\n| --- |\n| One |\n";
    let mut desk = Desk::with(report(content), cx);
    let mut heights = |size| {
        desk.act(|_, cx| Theme::update(cx, |theme| theme.font_size = size));
        let texts = desk.act(|window, _| gpui_kit::base::test_support::texts(window));
        ["Title", "A text", "let lantern = 1;", "One"].map(|content| {
            let text = texts.iter().find(|text| text.text() == content).unwrap();
            (content, text.bounds().size.height)
        })
    };
    let (usual, large) = (heights(px(16.)), heights(px(22.)));
    for ((content, usual), (_, large)) in usual.into_iter().zip(large) {
        assert!(large > usual * 1.3, "{content}: {usual} {large}");
    }
}

#[gpui_kit::test]
fn html_and_images_are_texts(cx: &mut TestAppContext) {
    let content = "<script>alert(1)</script>\n\nA <b>bold</b> word.\n\n\
                   ![A lantern](https://example.com/a.png) and ![][ref]\n\n\
                   <img src=\"https://example.com/b.png\">\n\n[ref]: https://example.com/c.png\n";
    let mut desk = Desk::with(report(content), cx);
    assert!(desk.has_text("<script>alert(1)</script>"));
    assert!(desk.has_text("A <b>bold</b> word."));
    assert!(desk.has_text("[Image: A lantern]"));
    assert!(desk.has_text("<img src="));
    let is_image =
        |element: &gpui_kit::test::ElementSnapshot| element.role() == Some(gpui_kit::Role::Image);
    assert!(!desk.elements().iter().any(is_image));
}

#[gpui_kit::test]
fn a_link_shows_its_target_before_it_opens(cx: &mut TestAppContext) {
    let mut desk = Desk::with(report("[Lanterns](https://example.com/lanterns)"), cx);
    let link = place(&mut desk, "Lanterns");
    assert!(!desk.has_text("https://example.com/lanterns"));
    desk.act(|window, cx| window.pointer_move(link, None, cx));
    desk.act(|window, cx| window.simulate_next_frame(cx));
    assert!(desk.has_text("https://example.com/lanterns"));
    assert_eq!(desk.cx.opened_url(), None);
    desk.click_at(link);
    let opened = desk.cx.opened_url();
    assert_eq!(opened.as_deref(), Some("https://example.com/lanterns"));
}

#[gpui_kit::test]
fn an_unsafe_link_is_a_text(cx: &mut TestAppContext) {
    for target in [
        "javascript:alert(1)",
        "JavaScript:alert(1)",
        "file:///etc/hosts",
        "x-apple.systempreferences:",
        "docs/README.md",
    ] {
        let mut desk = Desk::with(report(&format!("[Lanterns]({target})")), cx);
        let link = place(&mut desk, "Lanterns");
        desk.click_at(link);
        assert_eq!(desk.cx.opened_url(), None, "{target}");
    }
}

#[gpui_kit::test]
fn a_document_has_a_copy_and_a_use(cx: &mut TestAppContext) {
    let mut desk = Desk::with(report("# Lantern"), cx);
    desk.click(MARKDOWN, "copy");
    assert_eq!(desk.clipboard().0, "# Lantern");
    desk.click(MARKDOWN, "use");
    let clipping = Clipping::text("# Lantern");
    assert_eq!(desk.events(), [ReportEvent::Use(clipping)]);
}

#[gpui_kit::test]
fn a_document_next_to_another_text_has_the_height_of_its_content(cx: &mut TestAppContext) {
    let with_text = |content: &str| {
        let text = Text::new("HTML", "<p>\n", Language::Html, "document");
        report(content).with(text)
    };
    let mut desk = Desk::with(with_text("One line"), cx);
    desk.act(|_, _| {});
    let low = desk.section(0).bounds().size.height;
    desk.show(with_text(&"One line\n\n".repeat(5)));
    desk.act(|_, _| {});
    let high = desk.section(0).bounds().size.height;
    assert!(low < high, "{low} and {high}");
    desk.show(with_text(&"One line\n\n".repeat(100)));
    desk.act(|_, _| {});
    assert!(desk.has_text("Expand"));
}

#[gpui_kit::test]
fn the_keys_scroll_and_a_new_text_keeps_the_position(cx: &mut TestAppContext) {
    let content = |end: &str| {
        let lines: String = (0..200).map(|line| format!("line {line}\n\n")).collect();
        report(&(lines + end))
    };
    let is_at_top = |desk: &mut Desk| {
        let section = desk.section(0).bounds();
        let texts = desk.act(|window, _| gpui_kit::base::test_support::texts(window));
        let is_first = |text: &gpui_kit::base::test_support::TextSnapshot| {
            text.text() == "line 0" && section.contains(&text.bounds().center())
        };
        texts.iter().any(is_first)
    };
    let mut desk = Desk::with(content("a"), cx);
    desk.act(|window, cx| window.click("markdown", cx));
    assert!(is_at_top(&mut desk));
    desk.press("pagedown");
    desk.press("pagedown");
    assert!(!is_at_top(&mut desk));
    desk.show(content("b"));
    assert!(!is_at_top(&mut desk));
    desk.press("home");
    assert!(is_at_top(&mut desk));
}

#[gpui_kit::test]
fn a_large_document_does_not_block_the_window(cx: &mut TestAppContext) {
    let block = "## Title\n\nA text with a [link](https://example.com) and `code`.\n\n- item\n\n";
    let mut desk = Desk::new(cx);
    // The parser works in the background, so the first drawing has no text.
    desk.scroll_quickly(report(&block.repeat(LARGE / block.len())), "markdown");
}
