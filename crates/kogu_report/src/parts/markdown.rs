//! A formatted Markdown text.
//!
//! The text can come from an unknown source. The view shows HTML as text, loads no image,
//! and opens only links to web pages and mail addresses.

use std::sync::Arc;

use gpui_kit::{
    App, AppContext as _, Context, Entity, ImageSource, InteractiveElement as _, IntoElement,
    KeyDownEvent, ListOffset, ParentElement as _, Pixels, Render, SharedString,
    StatefulInteractiveElement as _, StyleRefinement, Styled as _, Window,
    base::{TestSupportExt as _, TestTextExt as _},
    canvas,
    component::{
        ActiveTheme as _,
        text::{
            MarkdownExtensions, MarkdownNode, MarkdownParseContext, MarkdownPlugin, TextView,
            TextViewState, TextViewStyle,
            markdown_ast::{Image, ImageReference, Node},
        },
        tooltip::Tooltip,
    },
    div,
    prelude::FluentBuilder as _,
    px, text,
};
use kogu_tool::format;
use kogu_ui::{elements::reading, theme::BODY};

use super::rows::{ROW_HEIGHT, scale};
use crate::{
    actions::{copy_button, copy_text, save, save_button, use_button},
    section::{Header, Host, PartOf, Section},
};

const TITLE: &str = "Preview";
const FILE_NAME: &str = "document.md";
/// The schemes that a link can open. Other links are texts.
const SCHEMES: [&str; 3] = ["http", "https", "mailto"];
/// The space above and below the text.
const PADDING: Pixels = px(12.);

/// The widest line of the target of a link.
const TARGET_WIDTH: Pixels = px(480.);

pub struct MarkdownSection {
    content: PartOf<String>,
    host: Host,
    text: Entity<TextViewState>,
    /// The parser needs the same extensions for each drawing.
    extensions: MarkdownExtensions,
    /// Whether the parser has the extensions. Until then, the view has no text.
    is_ready: bool,
}

impl Section for MarkdownSection {
    type Content = String;
    const IS_LARGE: bool = true;

    fn new(content: PartOf<String>, host: Host, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = cx.new(|cx| TextViewState::markdown("", cx));
        // The parser works in the background, and the height depends on its result.
        cx.observe(&text, |_, _, cx| cx.notify()).detach();
        Self {
            content,
            host,
            text,
            extensions: MarkdownExtensions::default()
                .raw_html(false)
                .plugin(ImageText),
            is_ready: false,
        }
    }

    fn update(&mut self, content: PartOf<String>, _: &mut Window, cx: &mut Context<Self>) {
        self.content = content;
        if self.is_ready {
            self.show_text(cx);
        }
    }

    fn header(&self, _: &mut Window, cx: &mut Context<Self>) -> Header {
        let name = "the Markdown text";
        let copy = copy_button(name).on_click(cx.listener(move |this, _, window, cx| {
            copy_text(&this.content, name, false, window, cx);
        }));
        let save = save_button(name).on_click(cx.listener(|this, _, window, cx| {
            let content = this.content.clone();
            save(
                FILE_NAME,
                false,
                move || String::clone(&content),
                window,
                cx,
            );
        }));
        let use_text = use_button(name).on_click(cx.listener(|this, _, _, cx| {
            this.host.use_text(this.content.as_str(), false, cx);
        }));
        Header {
            title: TITLE.into(),
            info: format::bytes(self.content.len() as u64).into(),
            actions: [copy, save, use_text]
                .map(IntoElement::into_any_element)
                .into(),
        }
    }

    fn content_height(&self, _: &Window, cx: &App) -> Pixels {
        let list = self.text.read(cx).list_state();
        let viewport = list.viewport_bounds();
        let hidden = list.max_offset_for_scrollbar().y;
        let last = list.item_count().checked_sub(1);
        let height = if hidden > px(0.) {
            viewport.size.height + hidden
        } else if let Some(last) = last.and_then(|last| list.bounds_for_item(last)) {
            last.bottom() - viewport.top()
        } else {
            ROW_HEIGHT * scale(cx)
        };
        height + PADDING * 2.
    }
}

/// Replaces an image with its description. An image can tell a server that the user reads
/// the text.
struct ImageText;

impl MarkdownPlugin for ImageText {
    fn name(&self) -> &str {
        "image-text"
    }

    fn render(&self, node: &MarkdownNode, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let text = SharedString::from(node.as_text().to_owned());
        div()
            .text_color(cx.theme().muted_foreground)
            .child(text.clone())
            .test_text(text)
    }

    fn parse(&self, node: &Node, cx: &MarkdownParseContext<'_>) -> Option<MarkdownNode> {
        let (Node::Image(Image { alt, .. }) | Node::ImageReference(ImageReference { alt, .. })) =
            node
        else {
            return None;
        };
        let text = if alt.is_empty() {
            "[Image]".to_owned()
        } else {
            format!("[Image: {alt}]")
        };
        let source = cx.node_source(node).unwrap_or_default().to_owned();
        Some(
            MarkdownNode::new(self.name().to_owned(), ())
                .text(text)
                .markdown(source),
        )
    }
}

/// Returns the changes to the standard style of the texts.
///
/// - The library measures the columns of a table with a fixed space, but draws a space that
///   grows with the text. The columns are then too narrow for a large text. An explicit
///   space is part of the measurement.
/// - The usual text size of the code is a number of pixels, so it does not follow the
///   settings.
fn text_style() -> TextViewStyle {
    TextViewStyle {
        table_cell: StyleRefinement::default().px_3(),
        code_block: StyleRefinement::default().text_size(BODY),
        ..TextViewStyle::default()
    }
}

/// Reports if the app can open the target of a link.
fn is_safe(url: &str) -> bool {
    url.split_once(':')
        .is_some_and(|(scheme, _)| SCHEMES.iter().any(|safe| scheme.eq_ignore_ascii_case(safe)))
}

impl MarkdownSection {
    fn show_text(&mut self, cx: &mut Context<Self>) {
        self.text
            .update(cx, |text, cx| text.set_text(&self.content, cx));
        cx.notify();
    }

    fn press(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let list = self.text.read(cx).list_state();
        let line = window.line_height();
        let page = list.viewport_bounds().size.height - line;
        match event.keystroke.key.as_str() {
            "up" => list.scroll_by(-line),
            "down" => list.scroll_by(line),
            "pageup" => list.scroll_by(-page),
            "pagedown" | "space" => list.scroll_by(page),
            "home" => list.scroll_to(ListOffset::default()),
            "end" => list.scroll_to_end(),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn render_text(&self) -> TextView {
        TextView::new(&self.text)
            .style(text_style())
            .markdown_extensions(self.extensions.clone())
            // No image reaches the renderer. The source is a second protection.
            .image_source(|_| ImageSource::Custom(Arc::new(|_, _| None)))
            .link(|link, _| is_safe(&link.url).then(|| link.clone()))
            .link_tooltip(|url, window, cx| {
                let url = url.clone();
                let text = move |_: &mut Window, _: &mut App| {
                    let text = div().max_w(TARGET_WIDTH).child(text!(url.clone()));
                    text.test_text(url.clone())
                };
                Tooltip::element(text).build(window, cx)
            })
            .on_link_click(|url, _, _, cx| {
                if is_safe(url) {
                    cx.open_url(url);
                }
            })
            .selectable(true)
            .scrollable(true)
            // The space is inside, so that the scroll bar is at the edge of the section.
            .px_4()
    }
}

impl Render for MarkdownSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let section = cx.weak_entity();
        let is_ready = self.is_ready;
        let text = self.text.read(cx);
        let is_reading = text.is_parsing() && text.list_state().item_count() == 0;
        let focus = self.text.read(cx).focus_handle().clone();
        let ring = cx.theme().ring;
        let label = SharedString::from(TITLE);
        div()
            .id("markdown")
            .test_support()
            .aria_label(label)
            .relative()
            .size_full()
            .py(PADDING)
            .text_size(BODY)
            .track_focus(&focus)
            .tab_index(0)
            .border_1()
            .border_color(ring.opacity(0.))
            .focus_visible(move |style| style.border_color(ring))
            .on_key_down(cx.listener(Self::press))
            .child(self.render_text())
            .when(is_reading, |this| {
                let message = div().absolute().inset_0();
                this.child(message.child(reading("Reading the text…", cx)))
            })
            .child(
                // The element above gave the extensions to the parser.
                canvas(
                    move |_, _, cx| {
                        if !is_ready {
                            cx.defer(move |cx| {
                                // The update fails only without the section.
                                let _ = section.update(cx, |this, cx| {
                                    this.is_ready = true;
                                    this.show_text(cx);
                                });
                            });
                        }
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .size_0(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_pages_and_mail_addresses_open() {
        for url in ["https://a.b", "HTTP://a.b", "mailto:a@b.c"] {
            assert!(is_safe(url), "{url}");
        }
        for url in [
            "javascript:a",
            " https:a",
            "file:///a",
            "data:text/html,a",
            "a/b",
            "#a",
            "//a.b",
            "",
        ] {
            assert!(!is_safe(url), "{url}");
        }
    }
}
