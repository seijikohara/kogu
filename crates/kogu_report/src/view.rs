//! The view of a result.

use std::{mem, path::PathBuf, sync::Arc};

use gpui_kit::{
    AnyElement, AnyWindowHandle, App, Context, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Render, Role, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window,
    base::{TestSupportExt as _, TestTextExt as _},
    component::{
        ActiveTheme as _, Icon, StyledExt as _, WindowExt as _, dialog::DialogId, h_flex,
        scroll::ScrollableElement as _, v_flex,
    },
    div, point,
    prelude::FluentBuilder as _,
    px,
};
use kogu_tool::{Clipping, Part, Report};
use kogu_ui::{assets::IconName, elements::caption, theme::BODY};

use crate::{
    actions::{copy_text, text_button},
    parts,
    section::{AnySection, Header, Host},
};

/// The greatest height of a large part next to another large part.
const HEIGHT_LIMIT: Pixels = px(420.);
/// The least height of the only large part. The view scrolls if the window is too low.
const LEAST_HEIGHT: Pixels = px(200.);

/// The height of the header and the field for the search.
const START_HEIGHT: Pixels = px(100.);

/// What the user wants to do with a part of a result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReportEvent {
    /// Use a value in another tool.
    Use(Clipping),
    /// Move the selected files to the Trash. The app asks the user and the tool first.
    Trash(Vec<PathBuf>),
}

/// The type and the title of a part. Two results with equal shapes share the state.
type Shape = (mem::Discriminant<Part>, SharedString);

/// Shows a result.
pub struct ReportView {
    report: Option<Arc<Report>>,
    shapes: Vec<Shape>,
    sections: Vec<Box<dyn AnySection>>,
    scroll: ScrollHandle,
    is_wrapped: bool,
    expanded: Option<Expanded>,
    window: AnyWindowHandle,
}

/// The part that uses the whole window.
struct Expanded {
    index: usize,
    dialog: DialogId,
}

impl EventEmitter<ReportEvent> for ReportView {}

impl ReportView {
    pub fn new(window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self {
            report: None,
            shapes: Vec::new(),
            sections: Vec::new(),
            scroll: ScrollHandle::new(),
            is_wrapped: true,
            expanded: None,
            window: window.window_handle(),
        }
    }

    /// Shows a result. If its parts have the same types and titles as before, the
    /// positions, the filters, and the revealed secrets stay.
    pub fn show(&mut self, report: Arc<Report>, window: &mut Window, cx: &mut Context<Self>) {
        let shape = |part| (mem::discriminant(part), parts::title(part));
        let shapes: Vec<Shape> = report.parts.iter().map(shape).collect();
        if self.report.is_some() && self.shapes == shapes {
            for (index, section) in self.sections.iter().enumerate() {
                section.update(&report, index, window, cx);
            }
        } else {
            self.remove_sections(cx);
            for index in 0..report.parts.len() {
                let host = Host::new(cx.weak_entity());
                let section = parts::create(&report, index, host, window, cx);
                section.set_wrap(self.is_wrapped, window, cx);
                self.sections.push(section);
            }
        }
        self.shapes = shapes;
        self.report = Some(report);
        cx.notify();
    }

    /// Removes the result, and hides all secrets again.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.remove_sections(cx);
        self.report = None;
        cx.notify();
    }

    fn remove_sections(&mut self, cx: &mut Context<Self>) {
        self.sections.clear();
        self.shapes.clear();
        self.scroll.set_offset(point(px(0.), px(0.)));
        if let Some(expanded) = self.expanded.take() {
            let window = self.window;
            // The owner of the view can be in an update of the window.
            cx.defer(move |cx| {
                // A closed window has no dialog.
                let _ = window.update(cx, |_, window, cx| {
                    window.close_dialog_by_id(expanded.dialog, cx);
                });
            });
        }
    }

    pub fn report(&self) -> Option<&Arc<Report>> {
        self.report.as_ref()
    }

    /// Copies the first value that the user can want: the first text, or the first fact.
    /// Returns `false` for a result without a text and without a fact, and for an empty
    /// value.
    pub fn copy_first(&self, window: &mut Window, cx: &mut App) -> bool {
        let Some(report) = &self.report else {
            return false;
        };
        let text = report.parts.iter().find_map(|part| match part {
            Part::Text(text) => Some((&text.content, text_name(&text.title), text.is_secret)),
            _ => None,
        });
        let fact = || {
            report.parts.iter().find_map(|part| match part {
                Part::Facts(facts) => {
                    let fact = facts.facts.first()?;
                    Some((&fact.value, fact.name.as_str(), fact.is_secret))
                }
                _ => None,
            })
        };
        let Some((value, name, is_secret)) = text.or_else(fact) else {
            return false;
        };
        if value.is_empty() {
            return false;
        }
        copy_text(value, name, is_secret, window, cx);
        true
    }

    /// Returns whether the result has a table or a visible text.
    pub fn can_find(&self, cx: &App) -> bool {
        self.found_section(cx).is_some()
    }

    /// Moves the focus to the filter of the first table. A result without a table opens the
    /// search in the first visible text. Returns `false` for a result without both.
    pub fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(index) = self.found_section(cx) else {
            return false;
        };
        self.sections[index].find(window, cx);
        self.show_start(index);
        cx.notify();
        true
    }

    /// Returns the section for the command that finds something.
    fn found_section(&self, cx: &App) -> Option<usize> {
        let sections = self.sections.iter().enumerate();
        let sections = sections.filter_map(|(index, it)| Some((it.findable(cx)?, index)));
        sections.min().map(|(_, index)| index)
    }

    /// Scrolls to a section if its start is outside the view.
    fn show_start(&self, index: usize) {
        let view = self.scroll.bounds();
        let section = self.scroll.bounds_for_item(index);
        let is_visible = section.is_some_and(|section| {
            let top = section.top() + self.scroll.offset().y;
            top >= view.top() && top + START_HEIGHT <= view.bottom()
        });
        if !is_visible {
            self.scroll.scroll_to_top_of_item(index);
        }
    }

    /// Sets whether the texts continue a long line in the next row.
    pub fn set_wrap(&mut self, is_on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.is_wrapped = is_on;
        for section in &self.sections {
            section.set_wrap(is_on, window, cx);
        }
        cx.notify();
    }

    /// Shows a part in the whole window.
    fn expand(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.weak_entity();
        let dialog = window.open_dialog(cx, move |dialog, window, cx| {
            let content = view.update(cx, |this, cx| this.render_expanded(index, window, cx));
            let view = view.clone();
            let size = window.viewport_size();
            dialog
                // The dialog keeps a margin around itself.
                .w(size.width)
                .h(size.height)
                .margin_top(px(0.))
                .p_0()
                .on_close(move |_, _, cx| {
                    // The view can be closed before the dialog.
                    let _ = view.update(cx, |this, cx| {
                        this.expanded = None;
                        cx.notify();
                    });
                })
                .children(content.ok().flatten())
        });
        self.expanded = Some(Expanded { index, dialog });
        cx.notify();
    }

    fn render_expanded(
        &self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let section = self.sections.get(index)?;
        let header = section.header(window, cx);
        // The button that closes the dialog is at the right edge.
        let header = render_header(header, cx).pr_12();
        let content = v_flex()
            .id(("expanded", index))
            .test_support()
            .size_full()
            .child(header)
            .child(div().flex_1().min_h_0().child(section.view()));
        Some(content.into_any_element())
    }

    fn render_section(
        &self,
        index: usize,
        has_one_large: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let section = &self.sections[index];
        let is_expanded = self
            .expanded
            .as_ref()
            .is_some_and(|expanded| expanded.index == index);
        let is_filling = section.is_large() && has_one_large;
        let height = section.content_height(window, cx);
        let mut header = section.header(window, cx);
        if section.is_large() && !has_one_large && height > HEIGHT_LIMIT {
            let button = text_button("expand", "Expand", "Expand to the window")
                .icon(Icon::new(IconName::Maximize2))
                .on_click(cx.listener(move |this, _, window, cx| this.expand(index, window, cx)));
            header.actions.push(button.into_any_element());
        }
        let has_header = !header.is_empty();
        let body = div()
            .id("body")
            .test_support()
            .w_full()
            .when(has_header, |this| {
                this.border_t_1().border_color(cx.theme().border)
            })
            .map(|this| match (section.is_large(), is_filling) {
                (true, true) => this.flex_1().min_h_0(),
                (true, false) => this.flex_none().h(height.min(HEIGHT_LIMIT)),
                (false, _) => this.flex_none(),
            })
            // An element can be in the window only once.
            .when(!is_expanded, |this| {
                if section.is_large() {
                    // The view of a large part has no height of its own. The height of a flexible
                    // element is known only to its absolute children.
                    let fill = div().absolute().inset_0().child(section.view());
                    this.relative().child(fill)
                } else {
                    this.child(section.view())
                }
            });
        v_flex()
            .id(("section", index))
            .test_support()
            .w_full()
            .map(|this| {
                if is_filling {
                    this.flex_1().min_h(LEAST_HEIGHT)
                } else {
                    this.flex_none().border_b_1()
                }
            })
            .border_color(cx.theme().border)
            .when(has_header, |this| this.child(render_header(header, cx)))
            .child(body)
            .into_any_element()
    }
}

/// Returns the name of a text for the messages and the labels.
pub fn text_name(title: &str) -> &str {
    if title.is_empty() { "the text" } else { title }
}

fn render_header(header: Header, cx: &App) -> gpui_kit::Div {
    let Header {
        title,
        info,
        actions,
    } = header;
    h_flex()
        .flex_none()
        .min_h_10()
        .gap_3()
        .pl_4()
        .pr_2()
        .when(!title.is_empty(), |this| {
            this.child(
                div()
                    .id("title")
                    .test_support()
                    .role(Role::Heading)
                    .aria_label(title.clone())
                    .min_w_0()
                    .truncate()
                    .text_size(BODY)
                    .font_semibold()
                    .child(title.clone())
                    .test_text(title),
            )
        })
        .when(!info.is_empty(), |this| {
            this.child(caption(info.clone(), cx).flex_none().test_text(info))
        })
        .child(h_flex().flex_none().ml_auto().gap_0p5().children(actions))
}

impl Render for ReportView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.sections.iter().filter(|part| part.is_large()).count();
        let has_one_large = count == 1;
        let sections: Vec<AnyElement> = (0..self.sections.len())
            .map(|index| self.render_section(index, has_one_large, window, cx))
            .collect();
        div()
            .relative()
            .size_full()
            .child(
                // The handle knows the positions of the direct children.
                v_flex()
                    .id("report")
                    .test_support()
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(sections),
            )
            .vertical_scrollbar(&self.scroll)
    }
}
