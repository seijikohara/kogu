//! Draws the page for a value without a tool.

use std::path::{Path, PathBuf};

use gpui_kit::{
    AnyElement, App, ClipboardItem, Context, Div, InteractiveElement as _, IntoElement, Keystroke,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window,
    base::TestSupportExt as _,
    component::{
        ActiveTheme as _, Icon, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        empty::EmptyContent,
        h_flex,
        input::{
            Editor, Enter, Escape, IndentInline, MoveDown, MoveUp, OutdentInline, RopeExt as _,
        },
        kbd::Kbd,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, rems,
};
use kogu_tool::{Clipping, format};
use kogu_ui::{
    assets::IconName,
    elements::{Described as _, button_caption, caption, code, empty, icon_button, quiet_icon},
    theme::{BODY, ruler_color},
};

use super::{Row, Section, Start, from_item};
use crate::{
    actions::{
        Confirm, FillFromClipboard, RemoveValue, SelectNext, SelectPrevious, VALUE_CONTEXT,
        WINDOW_CONTEXT, dispatch, key_text,
    },
    catalog::icon_of,
};

/// The widest content, in pixels. A longer line is difficult to read.
const WIDTH: f32 = 720.;
/// The height of the field shows about seven lines.
const FIELD_HEIGHT: f32 = 9.5;
/// The width of a column with tools. A narrow window has one column.
const COLUMN_WIDTH: f32 = 12.;
/// The number of the files that the page names.
const NAME_LIMIT: usize = 3;
/// The elements above the rows in the list that scrolls.
const ELEMENTS_ABOVE: usize = 2;
/// The width of the yellow mark at the selected row, in pixels.
const MARK_WIDTH: f32 = 3.;

impl Section {
    fn title(self) -> &'static str {
        match self {
            Self::Found => "Tools for the value",
            Self::Favorites => "Favorites",
            Self::Recent => "Recent tools",
            Self::Examples => "Examples",
        }
    }
}

impl Start {
    /// Scrolls to the selected row.
    pub(super) fn show_cursor(&self, cx: &App) {
        let Some(position) = self.cursor else { return };
        // The tools without a value are together in one element.
        let position = if self.has_value(cx) { position } else { 0 };
        self.scroll.scroll_to_item(ELEMENTS_ABOVE + position);
    }

    fn render_editor(&self, cx: &mut Context<Self>) -> AnyElement {
        let start = cx.weak_entity();
        let paste = move |item: &ClipboardItem, window: &mut Window, cx: &mut App| {
            let Some(clipping) = from_item(item) else {
                return false;
            };
            if matches!(clipping, Clipping::Text { .. }) {
                return false;
            }
            // The editor calls the function during its own update.
            let start = start.clone();
            window.defer(cx, move |window, cx| {
                // The window can be closed.
                let _ = start.update(cx, |start, cx| {
                    start.show(clipping, window, cx);
                    start.focus(window, cx);
                });
            });
            true
        };
        v_flex()
            .id("start-field")
            .test_support()
            .h(rems(FIELD_HEIGHT))
            .capture_action(cx.listener(|this, enter: &Enter, _, cx| {
                // Shift and Return add a line. The keys of an input method select a word.
                if !enter.shift && !this.editor.read(cx).is_composing() {
                    this.confirm(cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                let editor = this.editor.read(cx);
                let line = editor.cursor_position().line as usize;
                let is_last = line + 1 >= editor.text().lines_len();
                if is_last && !editor.is_composing() && this.step(true, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                if !this.editor.read(cx).is_composing() && this.step(false, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                if this.has_value(cx) && !this.editor.read(cx).is_composing() {
                    this.clear(window, cx);
                    cx.stop_propagation();
                }
            }))
            // Tab moves the focus, so the keyboard can leave the editor.
            .capture_action(|_: &IndentInline, window, cx| {
                window.focus_next(cx);
                cx.stop_propagation();
            })
            .capture_action(|_: &OutdentInline, window, cx| {
                window.focus_prev(cx);
                cx.stop_propagation();
            })
            .child(
                Editor::new(&self.editor)
                    .flex_1()
                    .aria_label("Value")
                    .text_size(BODY)
                    .on_paste(paste),
            )
            .into_any_element()
    }

    /// Shows a value that is not a visible text.
    fn render_held(&self, held: &Clipping, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let is_focused = self.held_focus.is_focused(window);
        let border = if is_focused { theme.ring } else { theme.input };
        let (icon, title, lines) = describe(held);
        let hidden = match held {
            Clipping::Paths(paths) => paths.len().saturating_sub(NAME_LIMIT),
            _ => 0,
        };
        h_flex()
            .id("start-value")
            .test_support()
            .role(Role::Group)
            .aria_label(title.clone())
            .track_focus(&self.held_focus)
            .key_context(VALUE_CONTEXT)
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| {
                this.step(true, cx);
            }))
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| {
                this.step(false, cx);
            }))
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.confirm(cx)))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(|this, _: &RemoveValue, window, cx| this.clear(window, cx)))
            .h(rems(FIELD_HEIGHT))
            .gap_3()
            .px_4()
            .rounded(theme.radius)
            .border_1()
            .border_color(border)
            .child(Icon::new(icon).size_6().text_color(theme.muted_foreground))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(div().text_size(BODY).font_semibold().child(title))
                    .children(lines.into_iter().enumerate().map(|(index, line)| {
                        let line = code(line, cx).text_size(BODY).w_full().truncate();
                        line.id(("line", index))
                    }))
                    .when(hidden > 0, |this| {
                        this.child(caption(format!("{hidden} more"), cx))
                    }),
            )
            .child(
                icon_button("remove-value", IconName::X, "Remove the value")
                    .on_click(cx.listener(|this, _, window, cx| this.clear(window, cx))),
            )
            .into_any_element()
    }

    fn render_commands(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let has_text = self.held.is_none() && self.editor.read(cx).text().len() > 0;
        let keys = key_text(&FillFromClipboard, WINDOW_CONTEXT, window);
        h_flex()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new("fill-from-clipboard")
                    .outline()
                    .small()
                    .icon(IconName::ClipboardPaste)
                    .label("Fill from the clipboard")
                    .when_some(keys, |this, keys| {
                        this.accessibility_description(keys.clone())
                            .child(Kbd::label(keys))
                    })
                    .on_click(dispatch(FillFromClipboard)),
            )
            .when(has_text, |this| {
                this.child(
                    Button::new("clear-value")
                        .ghost()
                        .small()
                        .label("Clear")
                        .on_click(cx.listener(|this, _, window, cx| this.clear(window, cx))),
                )
            })
    }

    /// Shows a tool.
    ///
    /// The component `List` takes the focus with a click. The focus here stays in the editor, and
    /// the keys of the editor select a row.
    fn render_row(
        &self,
        position: usize,
        row: &Row,
        is_selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let label = match &row.detail {
            Some(detail) => format!("{}: {detail}", row.tool.name),
            None => row.tool.name.to_owned(),
        };
        let has_return = is_selected && row.section == Section::Found;
        h_flex()
            .id(("start-row", position))
            .test_support()
            .role(Role::ListItem)
            .aria_label(label)
            .aria_selected(is_selected)
            .relative()
            .w_full()
            .min_w_0()
            .flex_none()
            .gap_2p5()
            .px_3()
            .py_1p5()
            .rounded(theme.radius)
            .hover(|style| style.bg(theme.list_hover))
            .when(is_selected, |this| {
                let mark = div()
                    .absolute()
                    .left_0()
                    .top_1()
                    .bottom_1()
                    .w(px(MARK_WIDTH))
                    .bg(ruler_color(cx));
                this.bg(theme.list_active).child(mark)
            })
            .on_click(cx.listener(move |this, _, _, cx| this.open(position, cx)))
            .child(quiet_icon(icon_of(row.tool), cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(BODY).truncate().child(row.tool.name))
                    .children(
                        row.detail
                            .clone()
                            .map(|detail| button_caption(detail, cx).truncate()),
                    ),
            )
            .children(
                Keystroke::parse("enter")
                    .ok()
                    .filter(|_| has_return)
                    .map(Kbd::new),
            )
            .into_any_element()
    }

    /// Shows the favorites, the recent tools, and the examples in columns.
    fn render_quick(&self, rows: &[Row], cx: &mut Context<Self>) -> AnyElement {
        let selected = self.selected(rows.len());
        let mut columns: Vec<(Section, Vec<AnyElement>)> = Vec::new();
        for (position, row) in rows.iter().enumerate() {
            let element = self.render_row(position, row, selected == Some(position), cx);
            match columns.last_mut() {
                Some((section, elements)) if *section == row.section => elements.push(element),
                _ => columns.push((row.section, vec![element])),
            }
        }
        h_flex()
            .id("quick-tools")
            .w_full()
            .flex_none()
            .flex_wrap()
            .items_start()
            .gap_x_4()
            .gap_y_5()
            .children(columns.into_iter().map(|(section, rows)| {
                v_flex()
                    .id(section.title())
                    .role(Role::List)
                    .aria_label(section.title())
                    .flex_1()
                    .min_w(rems(COLUMN_WIDTH))
                    .gap_0p5()
                    .child(heading(section.title(), cx))
                    .children(rows)
            }))
            .into_any_element()
    }

    fn render_unknown(&self, cx: &mut Context<Self>) -> AnyElement {
        let is_text = !matches!(self.held, Some(Clipping::Paths(_) | Clipping::Picture(_)));
        let title = "No tool knows the value";
        div()
            .id("unknown-value")
            .test_support()
            .role(Role::Status)
            .aria_label(title)
            .child(
                empty(IconName::ScanText, title, None).when(is_text, |this| {
                    let choose = Button::new("choose-tool")
                        .outline()
                        .small()
                        .label("Choose a tool…")
                        .on_click(cx.listener(|this, _, _, cx| this.choose(cx)));
                    this.content(EmptyContent::new().child(choose))
                }),
            )
            .into_any_element()
    }
}

impl Render for Start {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.rows(cx);
        let selected = self.selected(rows.len());
        let has_value = self.has_value(cx);
        let value = match self.held.clone() {
            Some(held) => self.render_held(&held, window, cx),
            None => self.render_editor(cx),
        };
        let top = v_flex()
            .flex_none()
            .w_full()
            .gap_2()
            .pb_5()
            .child(value)
            .child(self.render_commands(window, cx));
        let content: Vec<AnyElement> = if !has_value {
            vec![div().into_any_element(), self.render_quick(&rows, cx)]
        } else if self.is_unknown(cx) {
            vec![self.render_unknown(cx)]
        } else if rows.is_empty() {
            Vec::new()
        } else {
            let title = heading(Section::Found.title(), cx).into_any_element();
            let rows = rows.iter().enumerate().map(|(position, row)| {
                self.render_row(position, row, selected == Some(position), cx)
            });
            std::iter::once(title).chain(rows).collect()
        };
        h_flex()
            .id("start")
            .size_full()
            .items_start()
            .justify_center()
            .child(
                v_flex()
                    .id("start-content")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .items_center()
                    .px_6()
                    .pt_8()
                    .pb_6()
                    .children(
                        std::iter::once(top.into_any_element())
                            .chain(content)
                            .map(|element| {
                                div().flex_none().w_full().max_w(px(WIDTH)).child(element)
                            }),
                    ),
            )
    }
}

fn heading(title: &'static str, cx: &App) -> impl IntoElement + use<> {
    button_caption(title, cx)
        .id(title)
        .role(Role::Heading)
        .aria_label(title)
        .flex_none()
        .px_3()
        .pb_1()
        .font_medium()
}

/// Returns the icon, the title, and more lines for a value that is not a visible text.
fn describe(held: &Clipping) -> (IconName, SharedString, Vec<SharedString>) {
    match held {
        // The value must stay hidden, and the length can already help an attacker.
        Clipping::Text { .. } => (IconName::LockKeyhole, "A secret text".into(), Vec::new()),
        Clipping::Picture(bytes) => {
            let size = format::bytes(bytes.len() as u64);
            (
                IconName::Image,
                format!("An image, {size}").into(),
                Vec::new(),
            )
        }
        Clipping::Paths(paths) => {
            let name = |path: &PathBuf| SharedString::from(format::file_name(path));
            let title = match paths.as_slice() {
                [path] => name(path),
                _ => format::count(paths.len(), "file").into(),
            };
            let lines = if let [path] = paths.as_slice() {
                let folder = path.parent().unwrap_or(Path::new("/"));
                vec![folder.display().to_string().into()]
            } else {
                paths.iter().take(NAME_LIMIT).map(name).collect()
            };
            (IconName::File, title, lines)
        }
    }
}
