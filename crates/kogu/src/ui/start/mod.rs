//! The page for a value without a tool.

mod render;

use std::sync::Arc;

use gpui_kit::{
    App, AppContext as _, ClipboardEntry, ClipboardItem, Context, Entity, EventEmitter,
    FocusHandle, ScrollHandle, Window,
    component::input::{EditorState, InputEvent, Paste},
};
use kogu_tool::{Clipping, Group, Input};

use crate::{
    catalog::{Catalog, Recognizer},
    settings::Settings,
};

/// The number of examples on the page without a value.
const EXAMPLE_LIMIT: usize = 3;
/// The largest number of favorites, and of recent tools. The sidebar shows all favorites.
const QUICK_LIMIT: usize = 6;

/// What the user wants to do with the value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartEvent {
    /// Open a tool with an input. Without an input, the tool keeps its earlier values.
    Open(&'static str, Option<Input>),
    /// Select a tool for a value that no tool knows.
    Choose(Clipping),
}

/// The part of the page that contains a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    /// The tools for the value.
    Found,
    Favorites,
    Recent,
    Examples,
}

/// A tool that the user can open.
#[derive(Clone)]
struct Row {
    section: Section,
    tool: &'static kogu_tool::Info,
    detail: Option<String>,
    input: Option<Input>,
}

/// An order from the user that needs the answer of the tools.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wish {
    /// Open the selected row.
    Selected,
    /// Open a tool, if it knows the value.
    Tool(&'static str),
}

/// Shows the tools for a value.
pub struct Start {
    catalog: Catalog,
    editor: Entity<EditorState>,
    /// The text that the page put into the editor, until the user changes it. The tools share
    /// the text.
    given: Option<Arc<str>>,
    /// A value that the editor cannot show. It has the place of the editor.
    held: Option<Clipping>,
    held_focus: FocusHandle,
    recognizer: Entity<Recognizer>,
    examples: Vec<Row>,
    /// The selected row.
    cursor: Option<usize>,
    wish: Option<Wish>,
    scroll: ScrollHandle,
}

impl EventEmitter<StartEvent> for Start {}

impl Start {
    pub fn new(catalog: Catalog, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let recognizer = cx.new(|_| Recognizer::new(catalog.clone()));
        cx.observe(&recognizer, |this, _, cx| this.follow_answer(cx))
            .detach();
        cx.observe_global::<Settings>(|_, cx| cx.notify()).detach();
        let editor = cx.new(|cx| {
            // The search of the editor is slow in a long line, and each tool has a search.
            EditorState::new(window, cx)
                .searchable(false)
                .line_number(false)
                .folding(false)
                .auto_close(false)
                .soft_wrap(true)
                .placeholder("Paste a value, or drop a file")
        });
        cx.subscribe(&editor, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.follow_text(cx);
            }
        })
        .detach();
        Self {
            examples: examples(&catalog),
            catalog,
            editor,
            given: None,
            held: None,
            held_focus: cx.focus_handle().tab_stop(true),
            recognizer,
            cursor: None,
            wish: None,
            scroll: ScrollHandle::new(),
        }
    }

    /// Shows the tools for a value, for example for a dropped file.
    pub fn show(&mut self, clipping: Clipping, window: &mut Window, cx: &mut Context<Self>) {
        match clipping {
            Clipping::Text {
                text,
                is_secret: false,
            } => {
                self.held = None;
                self.given = Some(text.clone());
                self.editor
                    .update(cx, |editor, cx| editor.replace_all(text, window, cx));
                self.follow_text(cx);
            }
            clipping => {
                self.held = Some(clipping.clone());
                self.cursor = Some(0);
                self.wish = None;
                self.recognizer
                    .update(cx, |this, cx| this.ask(clipping, cx));
                cx.notify();
            }
        }
    }

    /// Removes the value.
    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show(Clipping::text(""), window, cx);
        self.focus(window, cx);
    }

    pub fn recognizer(&self) -> &Entity<Recognizer> {
        &self.recognizer
    }

    /// Moves the keyboard focus to the value. The next text replaces it.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.held.is_some() {
            self.held_focus.focus(window, cx);
        } else {
            self.editor.update(cx, |editor, cx| {
                editor.focus(window, cx);
                editor.select_all(window, cx);
            });
        }
    }

    /// Asks the tools after a change of the text.
    fn follow_text(&mut self, cx: &mut Context<Self>) {
        self.wish = None;
        let text = self.editor.read(cx).text();
        self.given.take_if(|given| *text != **given);
        if self.has_value(cx) {
            self.cursor = Some(0);
            let (editor, given) = (self.editor.clone(), self.given.clone());
            let read = move |cx: &App| read_text(&editor, given, cx);
            self.recognizer
                .update(cx, |this, cx| this.ask_later(read, cx));
        } else {
            self.cursor = None;
            self.recognizer.update(cx, Recognizer::clear);
        }
        cx.notify();
    }

    /// Performs the order of the user after the answer of the tools.
    fn follow_answer(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        if self.recognizer.read(cx).is_asking() {
            return;
        }
        match self.wish.take() {
            Some(Wish::Selected) => self.confirm(cx),
            Some(Wish::Tool(id)) => {
                let rows = self.rows(cx);
                if let Some(position) = rows.iter().position(|row| row.tool.id == id) {
                    self.open(position, cx);
                }
            }
            None => {}
        }
    }

    fn has_value(&self, cx: &App) -> bool {
        let text = self.editor.read(cx).text();
        self.held.is_some() || text.chars().any(|letter| !letter.is_whitespace())
    }

    /// Returns whether the tools answered, and no tool knows the value.
    fn is_unknown(&self, cx: &App) -> bool {
        let recognizer = self.recognizer.read(cx);
        self.has_value(cx) && !recognizer.is_asking() && recognizer.found().is_empty()
    }

    /// Returns the rows from the top to the bottom.
    fn rows(&self, cx: &App) -> Vec<Row> {
        if self.has_value(cx) {
            let found = self.recognizer.read(cx).found().iter();
            return found
                .map(|found| Row {
                    section: Section::Found,
                    tool: found.tool.info(),
                    detail: Some(found.recognition.description.clone()),
                    input: Some(found.recognition.input.clone()),
                })
                .collect();
        }
        let settings = Settings::get(cx);
        let quick = |section, id: &String| {
            Some(Row {
                section,
                tool: self.catalog.find(id)?.info(),
                detail: None,
                input: None,
            })
        };
        let favorites = settings.favorites.iter();
        let recent = settings.recent.iter();
        favorites
            .filter_map(|id| quick(Section::Favorites, id))
            .take(QUICK_LIMIT)
            .chain(
                recent
                    .filter(|id| !settings.is_favorite(id))
                    .filter_map(|id| quick(Section::Recent, id))
                    .take(QUICK_LIMIT),
            )
            .chain(self.examples.iter().cloned())
            .collect()
    }

    /// Returns the selected row. The number of the rows can be smaller than before.
    fn selected(&self, count: usize) -> Option<usize> {
        self.cursor?.min(count.checked_sub(1)?).into()
    }

    /// Moves the selection. Returns `false` if the key belongs to the text.
    fn step(&mut self, is_down: bool, cx: &mut Context<Self>) -> bool {
        let count = self.rows(cx).len();
        let selected = self.selected(count);
        let next = match (selected, is_down) {
            (None, true) => (count > 0).then_some(0),
            (Some(position), true) => Some((position + 1).min(count - 1)),
            (Some(position), false) if position > 0 => Some(position - 1),
            // Without a value, the selection returns to the empty field.
            (Some(_), false) if !self.has_value(cx) => None,
            (_, false) => return false,
        };
        self.cursor = next;
        self.show_cursor(cx);
        cx.notify();
        true
    }

    /// Opens the selected tool, or asks for a tool.
    fn confirm(&mut self, cx: &mut Context<Self>) {
        if self.has_value(cx) && self.recognizer.read(cx).is_asking() {
            self.wish = Some(Wish::Selected);
        } else if self.is_unknown(cx) {
            self.choose(cx);
        } else if let Some(position) = self.selected(self.rows(cx).len()) {
            self.open(position, cx);
        }
    }

    fn open(&mut self, position: usize, cx: &mut Context<Self>) {
        let Some(row) = self.rows(cx).into_iter().nth(position) else {
            return;
        };
        if row.section == Section::Found && self.recognizer.read(cx).is_asking() {
            // The row still belongs to the earlier value.
            self.wish = Some(Wish::Tool(row.tool.id));
        } else {
            cx.emit(StartEvent::Open(row.tool.id, row.input));
        }
    }

    /// Asks for a tool. A tool gets files and images only if it knows them.
    fn choose(&mut self, cx: &mut Context<Self>) {
        let clipping = match &self.held {
            Some(clipping) => clipping.clone(),
            None => read_text(&self.editor, self.given.clone(), cx),
        };
        if matches!(clipping, Clipping::Text { .. }) {
            cx.emit(StartEvent::Choose(clipping));
        }
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(clipping) = cx.read_from_clipboard().and_then(|item| from_item(&item)) {
            self.show(clipping, window, cx);
            self.focus(window, cx);
        }
    }
}

/// Returns the text of the editor. Only a text that the user changed needs a copy.
fn read_text(editor: &Entity<EditorState>, given: Option<Arc<str>>, cx: &App) -> Clipping {
    Clipping::text(given.unwrap_or_else(|| editor.read(cx).text().to_string().into()))
}

/// Returns the content of the clipboard. A copied file also has a text with its name, so
/// the files are more important than the text.
pub fn from_item(item: &ClipboardItem) -> Option<Clipping> {
    let paths = item.entries().iter().find_map(|entry| match entry {
        ClipboardEntry::ExternalPaths(paths) => Some(Clipping::Paths(paths.paths().to_vec())),
        _ => None,
    });
    let text = || item.text().map(Clipping::text);
    let image = || {
        item.entries().iter().find_map(|entry| match entry {
            ClipboardEntry::Image(image) => Some(Clipping::Picture(image.bytes.as_slice().into())),
            _ => None,
        })
    };
    let is_present = |clipping: &Clipping| clipping.as_clip().is_some();
    paths
        .filter(is_present)
        .or_else(|| text().filter(is_present))
        .or_else(|| image().filter(is_present))
}

/// Returns the first tool of each group that has an example.
fn examples(catalog: &Catalog) -> Vec<Row> {
    let example = |group| {
        catalog.of_group(group).find_map(|tool| {
            Some(Row {
                section: Section::Examples,
                tool: tool.info(),
                detail: Some(tool.info().summary.to_owned()),
                input: Some(tool.example(tool.first_mode())?),
            })
        })
    };
    let examples = Group::ALL.into_iter().filter_map(example);
    examples.take(EXAMPLE_LIMIT).collect()
}
