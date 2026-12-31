//! The hex editor.
//!
//! The view shows a file while the user changes its bytes. The document keeps the changes
//! in the memory, and only a save writes the file.

mod columns;
mod edit;
mod files;
mod grid;
mod job;
mod render;
mod scroll;
mod search;
mod segments;
mod values;

use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Pixels, Subscription, Window,
};
use kogu_files::hex::{Change, Content, Document};
use kogu_report::ReportView;
use kogu_tool::{Clipping, Problem, Report, format};

pub(super) use self::render::add_commands;
use self::{
    columns::Columns, edit::Typing, files::Trouble, grid::Visible, job::Job, scroll::GridScroll,
    search::Search, values::ByteOrder,
};
pub use self::{columns::Side, search::Bar};

/// The identifier of the tool that the editor replaces.
pub const TOOL: &str = "hex";

/// What the view wants from its page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HexEvent {
    /// The editor has another file now, or no file.
    Source(Option<PathBuf>),
    /// The editor could not open a file, and it shows no other one.
    Failed(Problem),
    /// The user loses something if the app ends now, or not.
    Unsaved(Option<String>),
    /// Use the selected bytes in another tool.
    Use(Clipping),
}

/// The bytes between two positions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// The byte where the selection started.
    pub anchor: u64,
    /// The byte that the user moves. The position after the last byte is possible.
    pub head: u64,
}

impl Selection {
    fn at(position: u64) -> Self {
        Self {
            anchor: position,
            head: position,
        }
    }

    /// Selects a range. An empty range gives a position.
    fn of(range: &Range<u64>) -> Self {
        Self {
            anchor: range.start,
            head: range.end.saturating_sub(1).max(range.start),
        }
    }

    /// Returns the selected bytes in a content with `length` bytes.
    pub fn range(self, length: u64) -> Range<u64> {
        let start = self.anchor.min(self.head).min(length);
        start..(self.anchor.max(self.head) + 1).min(length)
    }

    /// Returns whether the user selected more than a position.
    fn is_range(self) -> bool {
        self.anchor != self.head
    }
}

/// An open file. The view draws often, so it keeps copies of the state.
struct OpenFile {
    document: Arc<Mutex<Document>>,
    /// The path that the user selected.
    path: PathBuf,
    content: Content,
    /// The ranges that differ from the last save.
    changes: Vec<Change>,
    /// The number of steps of the document for each command of the user.
    undo: Vec<usize>,
    redo: Vec<usize>,
}

impl OpenFile {
    fn new(path: PathBuf, document: Document) -> Self {
        Self {
            path,
            content: document.content(),
            changes: Vec::new(),
            document: Arc::new(Mutex::new(document)),
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// A save on another thread holds the document, so the caller checks
    /// [`HexView::is_busy`] first.
    fn document(&self) -> MutexGuard<'_, Document> {
        lock(&self.document)
    }

    fn name(&self) -> String {
        format::file_name(&self.path)
    }

    /// Reads the state after a change of the document.
    fn renew(&mut self) {
        let document = lock(&self.document);
        self.content = document.content();
        // The document also lists the bytes that return after an undo and a redo.
        self.changes = if document.is_changed() {
            document.changes()
        } else {
            Vec::new()
        };
    }

    /// Explains what the user loses without a save.
    fn loss(&self) -> Option<String> {
        (!self.changes.is_empty()).then(|| {
            let (name, count) = (self.name(), self.changes.len());
            let verb = if count == 1 { "is" } else { "are" };
            let count = format::count(count, "change");
            format!("The file {name} has {count} that {verb} not on the disk.")
        })
    }
}

fn lock(document: &Mutex<Document>) -> MutexGuard<'_, Document> {
    // The document stays complete after a panic in a save.
    document.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A short message in the last line.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Message {
    text: String,
    is_problem: bool,
}

/// The view of the hex editor.
pub struct HexView {
    file: Option<OpenFile>,
    job: Option<Job>,
    side: Side,
    selection: Selection,
    typing: Typing,
    order: ByteOrder,
    search: Search,
    message: Option<Message>,
    trouble: Option<Trouble>,
    /// What the page already knows.
    loss: Option<String>,
    values: Entity<ReportView>,
    /// The next content of the panel. Several changes in a frame need one update.
    values_report: Option<Arc<Report>>,
    /// The number of changes of the bytes. The drawing keeps the bytes between two
    /// changes.
    revision: u64,
    visible: Visible,
    columns: Columns,
    /// The width of a character, from the last drawing.
    character: Pixels,
    scroll: GridScroll,
    is_dragging: bool,
    /// Whether the grid wants the focus as soon as it is visible.
    wants_focus: bool,
    width: Option<Pixels>,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<HexEvent> for HexView {}

impl HexView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let values = cx.new(|cx| ReportView::new(window, cx));
        let (search, mut subscriptions) = Search::new(window, cx);
        subscriptions.push(cx.subscribe(&values, Self::handle_values));
        subscriptions.push(cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.check_file(window, cx);
            }
        }));
        Self {
            file: None,
            job: None,
            side: Side::default(),
            selection: Selection::default(),
            typing: Typing::default(),
            order: ByteOrder::default(),
            search,
            message: None,
            trouble: None,
            loss: None,
            values,
            values_report: None,
            revision: 0,
            visible: Visible::default(),
            columns: Columns::new(0, 0),
            character: gpui_kit::px(1.),
            scroll: GridScroll::default(),
            is_dragging: false,
            wants_focus: false,
            width: None,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    /// Returns whether the view has a file. Otherwise the page shows its field.
    pub fn is_open(&self) -> bool {
        self.file.is_some()
    }

    /// Returns the path of the file.
    pub fn path(&self) -> Option<&Path> {
        self.file.as_ref().map(|file| file.path.as_path())
    }

    /// Returns the present bytes.
    pub fn content(&self) -> Option<&Content> {
        self.file.as_ref().map(|file| &file.content)
    }

    /// Returns whether the bytes differ from the last save.
    pub fn is_changed(&self) -> bool {
        let file = self.file.as_ref();
        file.is_some_and(|file| !file.changes.is_empty())
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    /// Returns the column in which the user edits.
    pub fn side(&self) -> Side {
        self.side
    }

    /// Returns whether new bytes move the later ones.
    pub fn is_inserting(&self) -> bool {
        self.typing.inserts
    }

    /// Returns the message in the last line.
    pub fn message(&self) -> Option<&str> {
        self.message.as_ref().map(|message| message.text.as_str())
    }

    /// Returns the reason why the editor cannot save or show the file.
    pub fn problem(&self) -> Option<&Problem> {
        self.trouble.as_ref().map(|trouble| &trouble.problem)
    }

    /// Returns the numbers and the character at the position.
    pub fn values(&self) -> &Entity<ReportView> {
        &self.values
    }

    /// Moves the keyboard focus to the bytes. Returns `false` without a file.
    pub fn focus(&self, window: &mut Window, cx: &mut App) -> bool {
        let is_open = self.is_open();
        if is_open {
            self.focus.focus(window, cx);
        }
        is_open
    }

    fn length(&self) -> u64 {
        self.content().map_or(0, Content::len)
    }

    fn selected(&self) -> Range<u64> {
        self.selection.range(self.length())
    }

    fn say(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.message = Some(Message {
            text: text.into(),
            is_problem: false,
        });
        cx.notify();
    }

    fn complain(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.message = Some(Message {
            text: text.into(),
            is_problem: true,
        });
        cx.notify();
    }

    /// Shows a problem in the last line.
    fn explain(&mut self, problem: &Problem, cx: &mut Context<Self>) {
        let text = format!("{} {}", problem.message, problem.hint);
        self.complain(text.trim(), cx);
    }

    /// Selects bytes, and makes the moved end visible.
    fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        self.mark(selection, cx);
        self.reveal(self.selection.head);
    }

    /// Selects bytes. The visible rows stay.
    fn mark(&mut self, selection: Selection, cx: &mut Context<Self>) {
        let last = self.length();
        self.selection = Selection {
            anchor: selection.anchor.min(last),
            head: selection.head.min(last),
        };
        self.typing.digit = None;
        self.message = None;
        self.show_values(cx);
    }

    /// Reads the state after a change of the document, and tells the page about it.
    fn renew(&mut self, cx: &mut Context<Self>) {
        self.revision += 1;
        if let Some(file) = &mut self.file {
            file.renew();
        }
        self.tell_loss(cx);
        cx.notify();
    }

    /// Tells the page what the user loses if the app ends now.
    fn tell_loss(&mut self, cx: &mut Context<Self>) {
        let save = self.saved_path().map(|path| {
            let name = format::file_name(path);
            format!(
                "Kogu is saving {name}. If you close Kogu now, the save stops, and the file \
                 does not get the new content."
            )
        });
        // The answer also covers a save that fails while the user reads the question.
        let changes = self.file.as_ref().and_then(OpenFile::loss);
        let losses: Vec<_> = save.into_iter().chain(changes).collect();
        let loss = (!losses.is_empty()).then(|| losses.join(" "));
        if self.loss != loss {
            self.loss.clone_from(&loss);
            cx.emit(HexEvent::Unsaved(loss));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_contains_both_ends() {
        let selection = Selection { anchor: 5, head: 3 };
        assert_eq!(selection.range(9), 3..6);
        assert_eq!(selection.range(4), 3..4);
        assert_eq!(Selection::at(4).range(4), 4..4);
        assert_eq!(Selection::at(0).range(4), 0..1);
        assert_eq!(Selection::of(&(2..6)).range(9), 2..6);
        assert_eq!(Selection::of(&(2..2)), Selection::at(2));
    }
}
