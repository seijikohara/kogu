//! The search for bytes, and the way to a position.

use std::num::IntErrorKind;

use gpui_kit::{
    AppContext as _, Context, Entity, Subscription, Window,
    component::input::{InputEvent, InputState},
};
use kogu_files::hex::{Direction, Found, Needle};
use kogu_tool::{Problem, format};

use super::{HexView, Selection, Side, job::JobKind};

/// The line above the bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    Find,
    GoTo,
}

pub(super) struct Search {
    /// The visible line.
    pub bar: Option<Bar>,
    pub needle: Entity<InputState>,
    /// The format of the needle.
    pub side: Side,
    pub ignores_case: bool,
    pub position: Entity<InputState>,
    /// Why the visible line has no result.
    pub problem: Option<String>,
    /// The bytes of the last result.
    found: Option<Selection>,
}

impl Search {
    pub fn new(window: &mut Window, cx: &mut Context<HexView>) -> (Self, Vec<Subscription>) {
        let needle = cx.new(|cx| InputState::new(window, cx).placeholder("Find"));
        let position = cx.new(|cx| InputState::new(window, cx).placeholder("1024 or 0x400"));
        let subscriptions = vec![
            cx.subscribe_in(&needle, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { shift, .. } => {
                    this.find(!shift, window, cx);
                }
                InputEvent::Change => this.forget_result(cx),
                _ => {}
            }),
            cx.subscribe_in(
                &position,
                window,
                |this, _, event, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.go_to(window, cx),
                    InputEvent::Change => this.forget_result(cx),
                    _ => {}
                },
            ),
        ];
        let search = Self {
            bar: None,
            needle,
            side: Side::Text,
            ignores_case: false,
            position,
            problem: None,
            found: None,
        };
        (search, subscriptions)
    }
}

/// Reads a position, such as `1024`, `1,024`, or `0x400`.
fn parse_position(text: &str, length: u64) -> Result<u64, String> {
    let digits: String = text
        .chars()
        .filter(|character| !character.is_whitespace() && !matches!(character, ',' | '_'))
        .collect();
    let hexadecimal = digits.strip_prefix("0x").or(digits.strip_prefix("0X"));
    let position = match hexadecimal {
        Some(digits) => u64::from_str_radix(digits, 16),
        None => digits.parse(),
    };
    match position {
        Ok(position) if position <= length => Ok(position),
        Err(error) if *error.kind() != IntErrorKind::PosOverflow => {
            Err("Type a number, such as 1024 or 0x400.".to_owned())
        }
        _ => Err(format!(
            "The file ends at {} (0x{length:x}).",
            format::number(length)
        )),
    }
}

impl HexView {
    /// Returns the visible line above the bytes.
    pub fn bar(&self) -> Option<Bar> {
        self.search.bar
    }

    /// Returns the reason why the visible line has no result.
    pub fn bar_problem(&self) -> Option<&str> {
        self.search.problem.as_deref()
    }

    /// Shows a line above the bytes, and selects its text.
    pub fn open_bar(&mut self, bar: Bar, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open() {
            return;
        }
        self.search.bar = Some(bar);
        self.search.problem = None;
        let input = match bar {
            Bar::Find => &self.search.needle,
            Bar::GoTo => &self.search.position,
        };
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            let end = input.value().len();
            input.set_selected_range(0..end, cx);
        });
        cx.notify();
    }

    pub(super) fn close_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.bar = None;
        self.focus(window, cx);
        cx.notify();
    }

    fn forget_result(&mut self, cx: &mut Context<Self>) {
        self.search.problem = None;
        self.search.found = None;
        cx.notify();
    }

    pub(super) fn set_needle_side(&mut self, side: Side, cx: &mut Context<Self>) {
        self.search.side = side;
        self.forget_result(cx);
    }

    pub(super) fn set_ignores_case(&mut self, ignores_case: bool, cx: &mut Context<Self>) {
        self.search.ignores_case = ignores_case;
        self.forget_result(cx);
    }

    /// Selects the next or the previous place of the needle.
    pub fn find(&mut self, is_forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.search.needle.read(cx).value();
        if text.is_empty() {
            self.open_bar(Bar::Find, window, cx);
            return;
        }
        let needle = match self.search.side {
            Side::Text => Needle::text(&text, self.search.ignores_case),
            Side::Hex => Needle::hexadecimal(&text),
        };
        let needle = match needle {
            Ok(needle) => needle,
            Err(problem) => {
                self.search.bar = Some(Bar::Find);
                self.search.problem = Some(format!("{} {}", problem.message, problem.hint));
                cx.notify();
                return;
            }
        };
        let Some(content) = self.content().cloned() else {
            return;
        };
        let start = self.selected().start;
        let (from, direction) = if is_forward {
            // The first search can find the bytes at the position.
            let is_result = self.search.found == Some(self.selection);
            (start + u64::from(is_result), Direction::Forward)
        } else {
            (start, Direction::Backward)
        };
        self.search.problem = None;
        let has_started = self.begin(
            JobKind::Find,
            move |control| content.find(&needle, from, direction, control),
            move |this, result, _, cx| this.show_result(result, is_forward, cx),
            window,
            cx,
        );
        if !has_started {
            self.complain("Wait until the editor finishes the present work.", cx);
        }
    }

    fn show_result(
        &mut self,
        result: Result<Option<Found>, Problem>,
        is_forward: bool,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(Some(found)) => {
                let selection = Selection::of(&found.range);
                // A long result starts in the view.
                self.reveal(selection.head);
                self.select(selection, cx);
                self.reveal(selection.anchor);
                self.search.found = Some(self.selection);
                if found.has_wrapped {
                    let end = if is_forward { "start" } else { "end" };
                    self.say(format!("The search continued from the {end}."), cx);
                }
            }
            Ok(None) => {
                self.search.problem = Some("There is no such place in the file.".to_owned());
                self.complain("There is no such place in the file.", cx);
            }
            Err(problem) if problem.is_canceled() => self.say("The search stopped.", cx),
            Err(problem) => self.explain(&problem, cx),
        }
    }

    pub(super) fn go_to(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.search.position.read(cx).value();
        match parse_position(&text, self.length()) {
            Ok(position) => {
                self.select(Selection::at(position), cx);
                self.close_bar(window, cx);
            }
            Err(problem) => {
                self.search.problem = Some(problem);
                cx.notify();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_is_a_decimal_or_a_hexadecimal_number() {
        let read = |text| parse_position(text, 5_000);
        assert_eq!(read(" 1,024 "), Ok(1_024));
        assert_eq!(read("0x400"), Ok(1_024));
        assert_eq!(read("5000"), Ok(5_000));
        for wrong in ["", "x", "0x", "12a", "-1", "0xg"] {
            assert_eq!(
                read(wrong),
                Err("Type a number, such as 1024 or 0x400.".to_owned()),
                "{wrong:?}"
            );
        }
        for late in ["5001", "0xffffffffffffffffffff", "99999999999999999999999"] {
            assert_eq!(
                read(late),
                Err("The file ends at 5,000 (0x1388).".to_owned())
            );
        }
    }
}
