//! A text with colored parts, such as the matches of a search.

mod areas;

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, Focusable as _, HighlightStyle,
    InteractiveElement as _, IntoElement, MouseMoveEvent, ParentElement as _, Pixels, Point,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    UnderlineStyle, Window, anchored,
    base::{TestSupportExt as _, TestTextExt as _},
    component::{
        ActiveTheme as _, Theme, h_flex,
        input::{
            Copy, EditorState, InputHitArea, Search, TextDecoration, TextDecorationCollection,
        },
        v_flex,
    },
    deferred, div, point,
    prelude::FluentBuilder as _,
    px, text,
};
use kogu_tool::Marks;
use kogu_ui::{
    elements::caption,
    theme::{CAPTION, mark_background, mark_color},
};

use self::areas::{areas, legend, marks_at};
use super::{
    find::Find,
    rows::scale,
    viewer::{self, Shown},
};
use crate::{
    actions::{copy_button, copy_text, save, save_button, use_button},
    section::{Content as _, Findable, Header, Host, PartOf, Section},
    view::text_name,
};

const FILE_NAME: &str = "text.txt";
const LANGUAGE: &str = "text";
const UNDERLINE: Pixels = px(2.);
/// The height of a legend in one row.
const LEGEND_HEIGHT: Pixels = px(32.);
/// The number of colors in the legend. A pattern can have hundreds of groups.
const LEGEND_LIMIT: usize = 12;
/// The distance between the pointer and the label.
const LABEL_DISTANCE: Pixels = px(16.);

/// The marks below the pointer.
struct Hovered {
    marks: Vec<usize>,
    /// The place where the pointer entered the marks.
    position: Point<Pixels>,
}

/// Shows the text in the editor component, with colors, a legend, and a label at the pointer.
///
/// No component has a legend. The label describes a part of the text, but `Tooltip` needs an
/// element.
pub struct MarksSection {
    marks: PartOf<Marks>,
    host: Host,
    editor: Entity<EditorState>,
    /// The part of the text in the editor.
    shown: Shown,
    /// The search in a text for which the search of the editor is too slow.
    find: Option<Entity<Find>>,
    colors: TextDecorationCollection,
    legend: Vec<(usize, SharedString)>,
    hovered: Option<Hovered>,
    is_wrapped: bool,
    /// The number of lines on the screen without scrolling, from the last drawing.
    rows: usize,
    _subscription: Subscription,
    _theme: Subscription,
}

impl Section for MarksSection {
    type Content = Marks;
    const IS_LARGE: bool = true;

    fn new(marks: PartOf<Marks>, host: Host, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let is_wrapped = true;
        let content = &marks.content;
        let shown = Shown::new(content);
        let editor = viewer::create(content, shown, LANGUAGE, is_wrapped, window, cx);
        let colors = editor.update(cx, |editor, cx| {
            editor.create_decorations_collection(Vec::new(), cx)
        });
        let mut this = Self {
            marks,
            host,
            // The label below the text belongs to the position of the cursor.
            _subscription: cx.observe(&editor, |_, _, cx| cx.notify()),
            // A decoration contains a color instead of its name.
            _theme: cx.observe_global::<Theme>(|this, cx| this.show_colors(cx)),
            rows: viewer::lines(&editor, cx),
            editor,
            shown,
            find: None,
            colors,
            legend: Vec::new(),
            hovered: None,
            is_wrapped,
        };
        this.show_marks(cx);
        this
    }

    fn update(&mut self, marks: PartOf<Marks>, window: &mut Window, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.marks, marks);
        if old.content != self.marks.content {
            let position = self.editor.read(cx).scroll_offset();
            let content = self.marks.content.as_str();
            self.find = None;
            let had_find = self.shown.needs_find();
            self.shown = Shown::new(content);
            if had_find || self.shown.needs_find() {
                // The replacement of a large text is slower than a new editor, and the search
                // changes its place.
                let had_focus = self.editor.focus_handle(cx).is_focused(window);
                let (shown, is_wrapped) = (self.shown, self.is_wrapped);
                self.editor = viewer::create(content, shown, LANGUAGE, is_wrapped, window, cx);
                self._subscription = cx.observe(&self.editor, |_, _, cx| cx.notify());
                self.colors = self.editor.update(cx, |editor, cx| {
                    if had_focus {
                        editor.focus(window, cx);
                    }
                    editor.create_decorations_collection(Vec::new(), cx)
                });
            } else {
                let content = content.to_owned();
                self.editor
                    .update(cx, |editor, cx| editor.set_value(content, window, cx));
            }
            self.rows = viewer::lines(&self.editor, cx);
            self.editor
                .update(cx, |editor, cx| editor.set_scroll_offset(position, cx));
        }
        self.show_marks(cx);
    }

    fn header(&self, _: &mut Window, cx: &mut Context<Self>) -> Header {
        let name = text_name(&self.marks.title);
        let copy = copy_button(name).on_click(cx.listener(|this, _, window, cx| {
            let marks = &*this.marks;
            copy_text(&marks.content, text_name(&marks.title), false, window, cx);
        }));
        let save = save_button(name).on_click(cx.listener(|this, _, window, cx| {
            let marks = this.marks.clone();
            save(FILE_NAME, false, move || marks.content.clone(), window, cx);
        }));
        let use_text = use_button(name).on_click(cx.listener(|this, _, _, cx| {
            this.host.use_text(this.marks.content.as_str(), false, cx);
        }));
        Header {
            title: self.marks.title(),
            info: viewer::info(&self.marks.content, self.shown, &self.editor, cx),
            actions: [copy, save, use_text]
                .map(IntoElement::into_any_element)
                .into(),
        }
    }

    fn content_height(&self, window: &Window, cx: &App) -> Pixels {
        let note = self.shown.note_height(cx);
        viewer::height(self.rows, window) + note + LEGEND_HEIGHT * scale(cx)
    }

    fn findable(&self, _: &App) -> Option<Findable> {
        Some(Findable::Text)
    }

    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shown.needs_find() {
            self.open_find(window, cx);
        } else {
            viewer::find(&self.editor, window, cx);
        }
    }

    fn set_wrap(&mut self, is_on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.is_wrapped = is_on;
        let content = &self.marks.content;
        viewer::set_wrap(&self.editor, content, self.shown, is_on, window, cx);
    }
}

impl MarksSection {
    /// Opens the search above the editor.
    fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let find = self.find.clone().unwrap_or_else(|| {
            let section = cx.weak_entity();
            let on_close = move |window: &mut Window, cx: &mut App| {
                // A view without the section has no search.
                let _ = section.update(cx, |this, cx| {
                    this.find = None;
                    this.editor
                        .update(cx, |editor, cx| editor.focus(window, cx));
                    cx.notify();
                });
            };
            let (marks, editor) = (self.marks.clone(), self.editor.clone());
            let shown = self.shown;
            cx.new(|cx| Find::new(marks, shown, editor, on_close, window, cx))
        });
        self.find = Some(find.clone());
        find.update(cx, |find, cx| find.focus(window, cx));
        cx.notify();
    }

    fn show_marks(&mut self, cx: &mut Context<Self>) {
        let legend = legend(&self.marks.marks).into_iter();
        self.legend = legend.map(|(color, label)| (color, label.into())).collect();
        self.hovered = None;
        self.show_colors(cx);
        cx.notify();
    }

    fn show_colors(&self, cx: &mut Context<Self>) {
        let end = self.shown.end();
        let areas = areas(&self.marks).into_iter();
        let areas = areas.take_while(|area| area.range.start < end);
        let colors = areas.map(|area| {
            let style = HighlightStyle {
                background_color: Some(mark_background(area.color, cx)),
                underline: Some(UnderlineStyle {
                    thickness: UNDERLINE,
                    color: Some(mark_color(area.color, cx)),
                    wavy: false,
                }),
                ..HighlightStyle::default()
            };
            TextDecoration::new(area.range.start..area.range.end.min(end), style)
        });
        let colors = colors.collect();
        self.colors.set(colors, cx);
    }

    /// Copies the complete text for a selection of the complete visible part.
    fn copy_selection(&mut self, _: &Copy, window: &mut Window, cx: &mut Context<Self>) {
        if self.shown.is_all_selected(&self.editor, window, cx) {
            cx.stop_propagation();
            let marks = &*self.marks;
            copy_text(&marks.content, text_name(&marks.title), false, window, cx);
        } else {
            cx.propagate();
        }
    }

    /// Returns the start of the character at a position in the window.
    fn character_at(&self, position: Point<Pixels>, cx: &App) -> Option<usize> {
        let editor = self.editor.read(cx);
        let InputHitArea::Text { offset, .. } = editor.hit_test(position)?.area else {
            return None;
        };
        // The offset is the end of the character if the pointer is on its right half.
        let content = &self.marks.content;
        let after = content.get(offset..)?.chars().next();
        let before = content.get(..offset)?.chars().next_back();
        let after = after.map(|character| offset..offset + character.len_utf8());
        let before = before.map(|character| offset - character.len_utf8()..offset);
        let is_below = |range: &std::ops::Range<usize>| {
            let bounds = editor.range_to_bounds(range);
            bounds.is_some_and(|bounds| bounds.contains(&position))
        };
        let mut characters = after.into_iter().chain(before);
        characters.find(is_below).map(|range| range.start)
    }

    fn move_pointer(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let offset = self.character_at(event.position, cx);
        let marks = offset
            .map(|offset| marks_at(&self.marks, offset))
            .unwrap_or_default();
        let old = self
            .hovered
            .as_ref()
            .map(|hovered| hovered.marks.as_slice());
        if old.unwrap_or_default() == marks {
            return;
        }
        self.hovered = (!marks.is_empty()).then_some(Hovered {
            marks,
            position: event.position,
        });
        cx.notify();
    }

    /// Joins the labels of some marks, from the outermost to the innermost.
    fn labels(&self, marks: &[usize]) -> SharedString {
        let labels = marks.iter().filter_map(|number| {
            let mark = self.marks.marks.get(*number)?;
            Some(mark.label.as_str())
        });
        labels.collect::<Vec<_>>().join(", ").into()
    }

    fn render_label(&self, hovered: &Hovered, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let label = self.labels(&hovered.marks);
        let label = div()
            .px_2()
            .py_1()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .text_size(CAPTION)
            .child(text!(label.clone()))
            .test_text(label);
        let place = anchored()
            .position(hovered.position + point(px(0.), LABEL_DISTANCE))
            .snap_to_window()
            .child(label);
        deferred(place).into_any_element()
    }

    fn render_legend(&self, window: &Window, cx: &App) -> impl IntoElement + use<> {
        let entry = |(color, label): &(usize, SharedString)| {
            h_flex()
                .id(("color", *color))
                .flex_none()
                .gap_1p5()
                .child(
                    div()
                        .size_3()
                        .bg(mark_background(*color, cx))
                        .border_b_2()
                        .border_color(mark_color(*color, cx)),
                )
                .child(caption(label.clone(), cx).test_text(label.clone()))
        };
        let rest = self.legend.len().saturating_sub(LEGEND_LIMIT);
        let has_focus = self.editor.focus_handle(cx).is_focused(window);
        let cursor = has_focus.then(|| marks_at(&self.marks, self.editor.read(cx).cursor()));
        let cursor = self.labels(&cursor.unwrap_or_default());
        let note =
            |id: &'static str, text: SharedString| caption(text.clone(), cx).id(id).test_text(text);
        h_flex()
            .flex_none()
            .flex_wrap()
            .min_h(LEGEND_HEIGHT * scale(cx))
            .gap_x_4()
            .gap_y_1()
            .px_4()
            .py_1()
            .border_t_1()
            .border_color(cx.theme().border)
            .children(self.legend.iter().take(LEGEND_LIMIT).map(entry))
            .when(rest > 0, |this| {
                this.child(note("rest", format!("{rest} more").into()))
            })
            .when(self.marks.marks.is_empty(), |this| {
                this.child(note("no-marks", "No marked parts".into()))
            })
            .when(!cursor.is_empty(), |this| {
                let text = format!("At the cursor: {cursor}");
                this.child(note("cursor", text.into()).ml_auto())
            })
    }
}

impl Render for MarksSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let section = cx.weak_entity();
        let follow_rows = viewer::follow_rows(&self.editor, self.rows, move |rows, cx| {
            // The update fails only without the section.
            let _ = section.update(cx, |this, cx| {
                this.rows = rows;
                cx.notify();
            });
        });
        let label = self.hovered.as_ref();
        let label = label.map(|hovered| self.render_label(hovered, cx));
        v_flex()
            .size_full()
            .capture_action(cx.listener(Self::copy_selection))
            .when(self.shown.needs_find(), |this| {
                this.on_action(cx.listener(|this, _: &Search, window, cx| {
                    this.open_find(window, cx);
                }))
            })
            .children(self.shown.render_note(&self.marks.content))
            .children(self.find.clone())
            .child(
                div()
                    .id("marks")
                    .test_support()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .on_mouse_move(cx.listener(Self::move_pointer))
                    .on_hover(cx.listener(|this, is_inside, _, cx| {
                        if !is_inside && this.hovered.take().is_some() {
                            cx.notify();
                        }
                    }))
                    .on_scroll(cx.listener(|this, _, _, cx| {
                        // The marks move away from the pointer.
                        if this.hovered.take().is_some() {
                            cx.notify();
                        }
                    }))
                    .child(viewer::render(&self.editor, &self.marks.title))
                    .child(follow_rows),
            )
            .child(self.render_legend(window, cx))
            .children(label)
    }
}
