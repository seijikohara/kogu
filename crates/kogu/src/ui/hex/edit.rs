//! The commands that change the bytes.

use std::ops::Range;

use gpui_kit::{App, ClipboardItem, Context, Window};
use kogu_files::hex::{Document, parse_hexadecimal};
use kogu_tool::{Clipping, Problem, format};
use kogu_ui::elements;

use super::{HexEvent, HexView, Selection, Side, columns::write_hex, job::JobKind};

/// The longest text that the window reads without a job, in bytes.
const SHORT_TEXT: usize = 1_000_000;
/// The highest number of bytes in a copy. A copy as numbers is three times as long.
const COPY_LIMIT: u64 = 16_000_000;
/// The answer to a removal while new bytes replace the old ones.
const NO_REMOVAL: &str = "Select “Insert” to remove bytes.";

/// How the next key changes the bytes.
#[derive(Clone, Debug, Default)]
pub(super) struct Typing {
    /// Whether new bytes move the later ones.
    pub inserts: bool,
    /// The first of the two digits of a byte.
    pub digit: Option<u8>,
    /// The unfinished word of an input method.
    pub composed: String,
}

/// Explains why the user cannot copy or use the selection.
fn too_long() -> Problem {
    let limit = format::bytes(COPY_LIMIT);
    Problem::new(format!("The selection has more than {limit}.")).hint("Select fewer bytes.")
}

/// Writes bytes in the format of a column.
fn write(bytes: &[u8], side: Side) -> String {
    match side {
        Side::Hex => write_hex(bytes),
        Side::Text => String::from_utf8_lossy(bytes).into_owned(),
    }
}

impl HexView {
    /// Performs an edit, and returns the range that it changed. `change` also returns the
    /// number of its steps in the document. One undo removes all of them.
    fn edit(
        &mut self,
        change: impl FnOnce(&mut Document) -> Result<(Range<u64>, usize), Problem>,
        cx: &mut Context<Self>,
    ) -> Option<Range<u64>> {
        self.typing.digit = None;
        if self.refuses_change(cx) {
            return None;
        }
        let file = self.file.as_mut()?;
        let result = change(&mut file.document());
        match result {
            Ok((range, steps)) => {
                if steps > 0 {
                    file.undo.push(steps);
                    file.redo.clear();
                }
                self.renew(cx);
                Some(range)
            }
            Err(problem) => {
                file.redo.clear();
                self.renew(cx);
                self.explain(&problem, cx);
                None
            }
        }
    }

    /// Writes bytes at the position, or in the place of the selection.
    pub(super) fn put(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        if bytes.is_empty() {
            return;
        }
        let selected = self.selected();
        let range = if self.typing.inserts {
            let is_replaced = self.selection.is_range();
            let old = selected.start..if is_replaced {
                selected.end
            } else {
                selected.start
            };
            self.edit(
                |document| {
                    let steps = 1 + usize::from(!old.is_empty());
                    document.remove(old.clone())?;
                    let range = document.insert(old.start, bytes).inspect_err(|_| {
                        // The selection stays if the new bytes have no space.
                        if !old.is_empty() {
                            document.undo();
                        }
                    })?;
                    Ok((range, steps))
                },
                cx,
            )
        } else {
            self.edit(
                |document| {
                    let end = selected.start + bytes.len() as u64;
                    // The document creates no step for equal bytes.
                    let is_equal = document.content().read(selected.start..end)? == bytes;
                    let range = document.overwrite(selected.start, bytes)?;
                    Ok((range, usize::from(!is_equal)))
                },
                cx,
            )
        };
        if let Some(range) = range {
            self.select(Selection::at(range.end), cx);
        }
    }

    /// Receives the text of a key or of an input method.
    pub(super) fn type_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.typing.composed.clear();
        if self.refuses_change(cx) {
            return;
        }
        if self.side == Side::Text {
            let text: String = text.chars().filter(|part| !part.is_control()).collect();
            self.put(text.as_bytes(), cx);
            return;
        }
        for character in text.chars().filter(|character| !character.is_whitespace()) {
            let Some(digit) = character
                .to_digit(16)
                .and_then(|digit| u8::try_from(digit).ok())
            else {
                self.complain(format!("“{character}” is not a hexadecimal digit."), cx);
                return;
            };
            match self.typing.digit.take() {
                Some(first) => self.put(&[first << 4 | digit], cx),
                None => {
                    self.typing.digit = Some(digit);
                    self.message = None;
                    let start = self.selected().start;
                    self.reveal(start);
                }
            }
        }
        cx.notify();
    }

    /// Removes the selection or the byte before the position. Without insertion, the
    /// position only moves.
    pub(super) fn delete_backward(&mut self, cx: &mut Context<Self>) {
        if self.typing.digit.take().is_some() {
            cx.notify();
            return;
        }
        let selected = self.selected();
        if !self.typing.inserts {
            let head = selected.start;
            let step = u64::from(!self.selection.is_range());
            self.select(Selection::at(head.saturating_sub(step)), cx);
        } else if self.selection.is_range() {
            self.remove(selected, cx);
        } else if let Some(before) = selected.start.checked_sub(1) {
            self.remove(before..selected.start, cx);
        }
    }

    /// Removes the selection or the byte at the position.
    pub(super) fn delete_forward(&mut self, cx: &mut Context<Self>) {
        if self.typing.inserts {
            let selected = self.selected();
            self.remove(selected, cx);
        } else {
            self.complain(NO_REMOVAL, cx);
        }
    }

    fn remove(&mut self, range: Range<u64>, cx: &mut Context<Self>) {
        if range.is_empty() {
            return;
        }
        let place = self.edit(|document| Ok((document.remove(range)?, 1)), cx);
        if let Some(place) = place {
            self.select(Selection::at(place.start), cx);
        }
    }

    /// Returns whether [`HexView::undo`] has an effect.
    pub fn can_undo(&self) -> bool {
        self.has_step(true)
    }

    /// Returns whether [`HexView::redo`] has an effect.
    pub fn can_redo(&self) -> bool {
        self.has_step(false)
    }

    fn has_step(&self, is_undo: bool) -> bool {
        let steps = |file: &super::OpenFile| {
            if is_undo {
                file.undo.len()
            } else {
                file.redo.len()
            }
        };
        !self.is_busy() && self.file.as_ref().is_some_and(|file| steps(file) > 0)
    }

    pub fn undo(&mut self, cx: &mut Context<Self>) {
        self.step(true, cx);
    }

    pub fn redo(&mut self, cx: &mut Context<Self>) {
        self.step(false, cx);
    }

    fn step(&mut self, is_undo: bool, cx: &mut Context<Self>) {
        if !self.has_step(is_undo) {
            return;
        }
        let Some(file) = &mut self.file else { return };
        let (from, to) = if is_undo {
            (&mut file.undo, &mut file.redo)
        } else {
            (&mut file.redo, &mut file.undo)
        };
        let Some(steps) = from.pop() else { return };
        let mut document = super::lock(&file.document);
        let step = || {
            if is_undo {
                document.undo()
            } else {
                document.redo()
            }
        };
        // The document forgets its oldest steps, so it can have fewer than the view.
        let range = std::iter::repeat_with(step).take(steps).flatten().last();
        drop(document);
        if range.is_some() {
            to.push(steps);
        } else {
            from.clear();
        }
        self.renew(cx);
        if let Some(range) = range {
            self.select(Selection::of(&range), cx);
        }
    }

    pub(super) fn set_inserting(&mut self, inserts: bool, cx: &mut Context<Self>) {
        self.typing.inserts = inserts;
        self.typing.digit = None;
        self.message = None;
        cx.notify();
    }

    /// Writes the text of the clipboard. The column of the position decides its format.
    pub(super) fn paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.refuses_change(cx) {
            return;
        }
        let text = cx
            .read_from_clipboard()
            .and_then(|item: ClipboardItem| item.text());
        let Some(text) = text.filter(|text| !text.is_empty()) else {
            self.complain("The clipboard has no text.", cx);
            return;
        };
        let is_hex = self.side == Side::Hex;
        let is_short = text.len() <= SHORT_TEXT;
        let read = move || {
            if is_hex {
                parse_hexadecimal(&text)
            } else {
                Ok(text.into_bytes())
            }
        };
        let finish = |this: &mut Self, bytes: Result<Vec<u8>, Problem>, cx: &mut Context<Self>| {
            match bytes {
                Ok(bytes) => this.put(&bytes, cx),
                Err(problem) => this.explain(&problem, cx),
            }
        };
        if is_short {
            finish(self, read(), cx);
        } else {
            let then = move |this: &mut Self, bytes, _: &mut Window, cx: &mut Context<Self>| {
                finish(this, bytes, cx);
            };
            self.begin(JobKind::Paste, move |_| read(), then, window, cx);
        }
    }

    /// Copies the selected bytes in the format of the column.
    pub fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let side = self.side;
        let format = match side {
            Side::Hex => "as numbers",
            Side::Text => "as text",
        };
        let count = self.selected_count();
        let name = format!("{count} {format}");
        self.read_selection(
            move |bytes| Ok(write(&bytes, side)),
            move |text, window, cx| elements::copy(text, &name, window, cx),
            window,
            cx,
        );
    }

    pub(super) fn cut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.refuses_change(cx) {
            return;
        }
        if self.typing.inserts {
            self.copy(window, cx);
            let selected = self.selected();
            if selected.end - selected.start <= COPY_LIMIT {
                self.remove(selected, cx);
            }
        } else {
            self.complain(NO_REMOVAL, cx);
        }
    }

    /// Sends the selected bytes to another tool, as a text or as numbers.
    pub fn use_selection(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.weak_entity();
        self.read_selection(
            move |bytes| match side {
                Side::Hex => Ok(write_hex(&bytes)),
                Side::Text => String::from_utf8(bytes).map_err(|_| {
                    Problem::new("The selected bytes are not UTF-8 text.").hint("Use the numbers.")
                }),
            },
            move |text, _, cx| {
                let clipping = Clipping::Text {
                    text: text.into(),
                    is_secret: false,
                };
                // The window can be closed.
                let _ = view.update(cx, |_, cx| cx.emit(HexEvent::Use(clipping)));
            },
            window,
            cx,
        );
    }

    /// Returns the size of the selection, such as `4 bytes`.
    pub(super) fn selected_count(&self) -> String {
        let selected = self.selected();
        let count = usize::try_from(selected.end - selected.start).unwrap_or(usize::MAX);
        format::count(count, "byte")
    }

    /// Reads the selected bytes in the background. A later edit does not change them.
    fn read_selection(
        &mut self,
        write: impl FnOnce(Vec<u8>) -> Result<String, Problem> + Send + 'static,
        then: impl FnOnce(String, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let selected = self.selected();
        let Some(content) = self.content().filter(|_| !selected.is_empty()).cloned() else {
            self.complain("There is no byte at the position.", cx);
            return;
        };
        if selected.end - selected.start > COPY_LIMIT {
            self.explain(&too_long(), cx);
            return;
        }
        let read = crate::work::perform(move || write(content.read(selected)?), cx);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(result) = read.await else { return };
            // The window can be closed.
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(text) => {
                    // The event handler of the page can read the view.
                    window.defer(cx, move |window, cx| then(text, window, cx));
                }
                Err(problem) => this.explain(&problem, cx),
            });
        })
        .detach();
    }
}
