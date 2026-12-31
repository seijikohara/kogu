//! A comparison of two texts in two columns.

mod layout;
mod line;
mod render;
mod sideways;

use std::{cell::RefCell, collections::HashSet};

use gpui_kit::{
    App, Context, FocusHandle, IntoElement as _, KeyDownEvent, ParentElement as _, Pixels,
    ScrollEvent, ScrollStrategy, Styled as _, UniformListScrollHandle, Window,
    component::{Disableable as _, Sizable as _, checkbox::Checkbox},
    div, px,
};
use kogu_tool::{Diff, format};
use kogu_ui::{assets::IconName, elements::icon_button};

use self::{
    layout::{Content, Place, place_of},
    render::LongLines,
    sideways::Sideways,
};
use super::rows::{page, scale};
use crate::section::{Header, Host, PartOf, Section};

const TITLE: &str = "Comparison";
const LINE_HEIGHT: Pixels = px(20.);
/// The height of the row with the titles of both texts.
const TITLES_HEIGHT: Pixels = px(28.);
/// The lines between the areas, and the lines that show the focus.
const LINES: Pixels = px(3.);
/// The number of rows above a change after a movement to it.
const ROWS_ABOVE: usize = 3;
/// The number of characters that the arrow keys move the text.
const KEY_STEP: f32 = 8.;

/// Shows both texts next to each other.
///
/// The component `diff` gives VoiceOver two separate texts for a changed row. Each row here
/// tells both texts in one label.
pub struct DiffSection {
    diff: PartOf<Diff>,
    content: Content,
    only_changes: bool,
    /// The starts of the hidden rows that the user opened.
    opened: HashSet<usize>,
    /// The number of the change that the user moved to.
    current: Option<usize>,
    is_wrapped: bool,
    places: Vec<Place>,
    /// The width in characters of the places. `None` asks for new places.
    layout: Option<Option<usize>>,
    long_lines: RefCell<LongLines>,
    /// The width of a character, from the last drawing.
    character: Pixels,
    scroll: UniformListScrollHandle,
    sideways: Sideways,
    focus: FocusHandle,
}

impl Section for DiffSection {
    type Content = Diff;
    const IS_LARGE: bool = true;

    fn new(diff: PartOf<Diff>, _: Host, _: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            content: Content::new(&diff),
            diff,
            only_changes: false,
            opened: HashSet::new(),
            current: None,
            is_wrapped: true,
            places: Vec::new(),
            layout: None,
            long_lines: RefCell::default(),
            character: px(1.),
            scroll: UniformListScrollHandle::new(),
            sideways: Sideways::default(),
            focus: cx.focus_handle(),
        }
    }

    fn update(&mut self, diff: PartOf<Diff>, _: &mut Window, cx: &mut Context<Self>) {
        self.content = Content::new(&diff);
        self.diff = diff;
        let count = self.content.changes.len();
        self.current = self.current.filter(|current| *current < count);
        self.arrange(cx);
    }

    fn header(&self, _: &mut Window, cx: &mut Context<Self>) -> Header {
        let count = self.content.changes.len();
        let info = match self.current {
            _ if count == 0 => "No changes".to_owned(),
            Some(current) => {
                let [current, count] = [current + 1, count].map(|n| format::number(n as u64));
                format!("Change {current} of {count}")
            }
            None => format::count(count, "change"),
        };
        let only_changes = Checkbox::new("only-changes")
            .small()
            .label("Only changes")
            .checked(self.only_changes)
            .on_click(cx.listener(|this, is_on: &bool, _, cx| {
                this.only_changes = *is_on;
                this.opened.clear();
                this.arrange(cx);
            }));
        let button = |id, icon, label, is_forward| {
            icon_button(id, icon, label)
                .disabled(count == 0)
                .on_click(cx.listener(move |this, _, _, cx| this.go(is_forward, cx)))
                .into_any_element()
        };
        let previous = button(
            "previous-change",
            IconName::ArrowUp,
            "Previous change",
            false,
        );
        let next = button("next-change", IconName::ArrowDown, "Next change", true);
        Header {
            title: TITLE.into(),
            info: info.into(),
            actions: vec![
                // The space separates the text from the first arrow.
                div().mr_2().child(only_changes).into_any_element(),
                previous,
                next,
            ],
        }
    }

    fn content_height(&self, _: &Window, cx: &App) -> Pixels {
        // The places exist after the first layout.
        let rows = if self.places.is_empty() {
            self.diff.rows.len()
        } else {
            self.places.len()
        };
        (LINE_HEIGHT * rows.max(1) as f32 + TITLES_HEIGHT) * scale(cx) + LINES
    }

    fn set_wrap(&mut self, is_on: bool, _: &mut Window, cx: &mut Context<Self>) {
        self.is_wrapped = is_on;
        self.arrange(cx);
    }
}

impl DiffSection {
    /// Asks for new places in the next drawing.
    fn arrange(&mut self, cx: &mut Context<Self>) {
        self.layout = None;
        self.long_lines.get_mut().clear();
        cx.notify();
    }

    /// Returns the number of the first visible place.
    fn top(&self, cx: &App) -> usize {
        let offset = self.scroll.0.borrow().base_handle.offset().y;
        // The position of a row is not exact, so the half of a row belongs to the next one.
        let top = f64::from(-offset) / f64::from(LINE_HEIGHT * scale(cx));
        top.round().max(0.) as usize
    }

    fn scroll_to(&self, place: usize, cx: &mut Context<Self>) {
        let place = place.min(self.places.len().saturating_sub(1));
        self.scroll
            .scroll_to_item_strict(place, ScrollStrategy::Top);
        cx.notify();
    }

    /// Moves to the next or to the previous change. The first change follows the last one.
    fn go(&mut self, is_forward: bool, cx: &mut Context<Self>) {
        let changes = &self.content.changes;
        let Some(last) = changes.len().checked_sub(1) else {
            return;
        };
        let next = match (self.current, is_forward) {
            (Some(current), true) if current < last => current + 1,
            (Some(current), false) if current > 0 => current - 1,
            (Some(_), true) => 0,
            (Some(_), false) => last,
            (None, _) => {
                let top = match self.places.get(self.top(cx)) {
                    Some(Place::Row { row, .. }) => *row,
                    Some(Place::Fold(rows)) => rows.start,
                    None => 0,
                };
                let below = changes.partition_point(|change| change.start < top);
                if is_forward {
                    if below > last { 0 } else { below }
                } else {
                    below.checked_sub(1).unwrap_or(last)
                }
            }
        };
        let place = place_of(&self.places, changes[next].start);
        self.current = Some(next);
        self.scroll
            .scroll_to_item_strict_with_offset(place, ScrollStrategy::Top, ROWS_ABOVE);
        cx.notify();
    }

    fn press(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A row with hidden lines handles its own keys.
        if !self.focus.is_focused(window) {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        let key = event.keystroke.key.as_str();
        if modifiers.platform || modifiers.control || modifiers.alt || modifiers.function {
            return;
        }
        let top = self.top(cx);
        let page = page(&self.scroll, LINE_HEIGHT * scale(cx));
        match key {
            "enter" => self.go(!modifiers.shift, cx),
            "up" => self.scroll_to(top.saturating_sub(1), cx),
            "down" => self.scroll_to(top + 1, cx),
            "pageup" => self.scroll_to(top.saturating_sub(page), cx),
            "pagedown" => self.scroll_to(top + page, cx),
            "home" => self.scroll_to(0, cx),
            "end" => self.scroll_to(usize::MAX, cx),
            "left" => self.move_sideways(-self.character * KEY_STEP, cx),
            "right" => self.move_sideways(self.character * KEY_STEP, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn move_sideways(&self, distance: Pixels, cx: &mut Context<Self>) {
        if self.sideways.move_by(distance) {
            cx.notify();
        }
    }

    fn scroll_sideways(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta = event.delta.pixel_delta(window.line_height());
        // A movement of the fingers is never exactly vertical.
        if delta.x.abs() > delta.y.abs() {
            self.move_sideways(-delta.x, cx);
        }
    }

    /// Creates the places for a width in characters, and keeps the first visible row.
    fn create_places(&mut self, columns: usize, cx: &App) {
        let wrap = self.is_wrapped.then_some(columns);
        if self.layout == Some(wrap) {
            return;
        }
        let top = self.top(cx);
        let row = match self.places.get(top) {
            Some(Place::Row { row, .. }) if top > 0 => Some(*row),
            Some(Place::Fold(rows)) if top > 0 => Some(rows.start),
            _ => None,
        };
        self.places = self
            .content
            .places(&self.diff, wrap, self.only_changes, &self.opened);
        self.layout = Some(wrap);
        self.long_lines.get_mut().clear();
        if let Some(row) = row {
            let place = place_of(&self.places, row);
            self.scroll
                .scroll_to_item_strict(place, ScrollStrategy::Top);
        }
    }
}
