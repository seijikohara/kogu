//! The list of the events.

use std::ops::Range;

use gpui_kit::{
    AnyElement, App, Context, Entity, Hsla, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Pixels, Role, ScrollStrategy, StatefulInteractiveElement as _, Styled as _,
    Window,
    base::TestSupportExt as _,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input as InputBox, InputEvent, InputState},
        scroll::Scrollbar,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, uniform_list,
};
use kogu_tool::{Direction, Tone, format};
use kogu_ui::{
    assets::IconName,
    elements::{button_caption, caption, copy, empty, quiet_icon},
    theme::{BODY, CAPTION, tone_color},
};

use super::{
    SessionView,
    log::{Change, Entry, clock_seconds, direction_name},
};

/// The height of a row at the original text size.
const ROW: Pixels = px(28.);
/// The distance from the end that still counts as the end.
const END_MARGIN: Pixels = px(2.);
/// The part of a long title that a row draws.
const VISIBLE_CHARACTERS: usize = 200;

/// Returns the icon and the color of a direction. VoiceOver reads its name.
pub(super) fn direction_icon(direction: Direction, cx: &App) -> (IconName, Hsla) {
    let quiet = cx.theme().muted_foreground;
    match direction {
        Direction::Received => (IconName::ArrowDown, quiet),
        Direction::Sent => (IconName::ArrowUp, quiet),
        Direction::State => (IconName::Info, quiet),
        Direction::Failed => (IconName::CircleX, tone_color(Tone::Bad, cx)),
    }
}

/// Returns the start of a text in one line.
fn visible(text: &str) -> String {
    let start = text.chars().take(VISIBLE_CHARACTERS);
    start
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect()
}

fn row_height(cx: &App) -> Pixels {
    ROW * (cx.theme().font_size / px(16.))
}

impl SessionView {
    /// Returns whether the last row is visible.
    pub(super) fn is_at_end(&self) -> bool {
        let state = self.scroll.0.borrow();
        // A list that never had a drawing has no height, so it is at its end.
        let below = state.base_handle.max_offset().y + state.base_handle.offset().y;
        below <= END_MARGIN
            || state
                .deferred_scroll_to_item
                .is_some_and(|item| item.item_index == usize::MAX)
    }

    /// Keeps the last row or the present rows visible after a change of the list.
    pub(super) fn follow(&mut self, was_at_end: bool, change: Change) {
        if was_at_end {
            self.go_to_end();
            return;
        }
        self.unseen = (self.unseen + change.added).min(self.log.rows());
        let state = self.scroll.0.borrow();
        if let Some(size) = state.last_item_size.filter(|_| change.removed > 0) {
            // The removed rows were above the visible ones.
            let mut offset = state.base_handle.offset();
            offset.y = (offset.y + size.item.height * change.removed as f32).min(px(0.));
            state.base_handle.set_offset(offset);
        }
    }

    fn go_to_end(&mut self) {
        self.unseen = 0;
        self.scroll.scroll_to_bottom();
    }

    pub(super) fn handle_filter(
        &mut self,
        filter: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::Change) {
            self.log.filter(&filter.read(cx).value());
            match self.selected.and_then(|number| self.log.row(number)) {
                Some(row) => self.scroll.scroll_to_item(row, ScrollStrategy::Nearest),
                None => self.go_to_end(),
            }
            self.show_event(window, cx);
            cx.notify();
        }
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.log.clear();
        self.selected = None;
        self.unseen = 0;
        self.show_event(window, cx);
        cx.notify();
    }

    /// Selects an event. `None` follows the last event again.
    fn select(&mut self, number: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = number;
        match number.and_then(|number| self.log.row(number)) {
            Some(row) => self.scroll.scroll_to_item(row, ScrollStrategy::Nearest),
            None => self.go_to_end(),
        }
        self.show_event(window, cx);
        cx.notify();
    }

    fn press(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let Some(last) = self.log.rows().checked_sub(1) else {
            return;
        };
        if key.modifiers.modified() {
            return;
        }
        let row = self.selected.and_then(|number| self.log.row(number));
        let page = {
            let height = self.scroll.0.borrow().base_handle.bounds().size.height;
            ((height / row_height(cx)) as usize)
                .saturating_sub(1)
                .max(1)
        };
        let row = match (key.key.as_str(), row) {
            ("escape", _) if self.selected.is_some() => {
                cx.stop_propagation();
                self.select(None, window, cx);
                return;
            }
            ("home", _) => 0,
            ("end", _) | ("up" | "down" | "pageup" | "pagedown", None) => last,
            ("up", Some(row)) => row.saturating_sub(1),
            ("down", Some(row)) => row + 1,
            ("pageup", Some(row)) => row.saturating_sub(page),
            ("pagedown", Some(row)) => row + page,
            _ => return,
        };
        cx.stop_propagation();
        let number = self.log.at(row.min(last)).map(|entry| entry.number);
        self.select(number, window, cx);
    }

    /// Copies the visible rows of the list as text.
    fn copy_all(&self, window: &mut Window, cx: &mut Context<Self>) {
        let name = format::count(self.log.rows(), "event");
        copy(self.log.text(), &name, window, cx);
    }

    /// Shows the events, and follows the newest one.
    ///
    /// The component `List` has no page keys, and moves from the last row to the first one.
    pub(super) fn render_list(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.is_at_end() {
            self.unseen = 0;
        }
        let is_empty = self.log.rows() == 0;
        let removed = self.log.removed();
        v_flex()
            .size_full()
            .min_w_0()
            .child(
                h_flex()
                    .flex_none()
                    .h_10()
                    .gap_1()
                    .pl_4()
                    .pr_2()
                    .child(
                        InputBox::new(&self.filter)
                            .id("event-filter")
                            .aria_label("Filter the events")
                            .small()
                            .flex_1()
                            .min_w_0()
                            .cleanable(true)
                            .prefix(quiet_icon(IconName::Search, cx)),
                    )
                    .child(
                        Button::new("clear-events")
                            .ghost()
                            .small()
                            .label("Clear")
                            .accessibility_label("Clear the list of the events")
                            .disabled(self.log.is_empty())
                            .on_click(cx.listener(|this, _, window, cx| this.clear(window, cx))),
                    )
                    .child(
                        Button::new("copy-events")
                            .ghost()
                            .small()
                            .label("Copy all")
                            .accessibility_label("Copy all times and titles of the events")
                            .disabled(is_empty)
                            .on_click(cx.listener(|this, _, window, cx| this.copy_all(window, cx))),
                    ),
            )
            .children((removed > 0).then(|| {
                let count = usize::try_from(removed).unwrap_or(usize::MAX);
                caption(
                    format!(
                        "Removed {} from the start",
                        format::count(count, "old event")
                    ),
                    cx,
                )
                .id("removed-events")
                .test_support()
                .aria_label(format!("Removed {}", format::count(count, "old event")))
                .flex_none()
                .px_4()
                .pb_1()
            }))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .child(self.render_rows(is_empty, cx))
                    .children(self.render_new_events(cx)),
            )
            .into_any_element()
    }

    fn render_rows(&self, is_empty: bool, cx: &mut Context<Self>) -> AnyElement {
        if is_empty {
            let (icon, title) = if self.log.is_empty() {
                (IconName::List, "There are no events yet")
            } else {
                (IconName::ListFilter, "No event matches the filter")
            };
            return div()
                .id("no-events")
                // The commands of the window need a focus while the fields are away.
                .track_focus(&self.focus)
                .size_full()
                .child(empty(icon, title, None))
                .into_any_element();
        }
        let ring = cx.theme().ring;
        let rows = cx.processor(|this, rows: Range<usize>, _, cx| {
            let rows = rows.filter_map(|row| Some(this.render_row(row, this.log.at(row)?, cx)));
            rows.collect::<Vec<_>>()
        });
        div()
            .id("events")
            .test_support()
            .role(Role::ListBox)
            .aria_label("Events")
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .tab_index(0)
            .border_1()
            .border_color(ring.opacity(0.))
            .focus_visible(move |style| style.border_color(ring))
            .on_key_down(cx.listener(Self::press))
            // The button for the new events depends on the visible rows.
            .on_scroll(cx.listener(|_, _, _, cx| cx.notify()))
            .child(
                uniform_list("event-rows", self.log.rows(), rows)
                    .size_full()
                    .track_scroll(&self.scroll),
            )
            .child(Scrollbar::vertical(&self.scroll))
            .into_any_element()
    }

    fn render_row(&self, row: usize, entry: &Entry, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let number = entry.number;
        let is_selected = self.selected == Some(number);
        let (icon, color) = direction_icon(entry.direction, cx);
        let (title, detail) = (visible(&entry.title), visible(&entry.detail));
        let time = clock_seconds(entry.time);
        let direction = direction_name(entry.direction);
        h_flex()
            .id(("event", row))
            .test_support()
            .role(Role::ListBoxOption)
            .aria_label(format!("{direction}, {title}, {detail}, {time}"))
            .aria_selected(is_selected)
            .aria_position_in_set(row + 1)
            .aria_size_of_set(self.log.rows())
            .w_full()
            .h(row_height(cx))
            .gap_2()
            .pl_4()
            .pr_4()
            .map(|this| {
                if is_selected {
                    this.bg(theme.list_active)
                } else {
                    this.hover(|style| style.bg(theme.list_hover))
                }
            })
            .on_click(cx.listener(move |this, _, window, cx| {
                this.focus.focus(window, cx);
                this.select(Some(number), window, cx);
            }))
            .child(
                button_caption(time, cx)
                    .flex_none()
                    .font_family(theme.mono_font_family.clone()),
            )
            .child(Icon::new(icon).small().flex_none().text_color(color))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(BODY)
                    .child(title),
            )
            .child(
                div()
                    .flex_none()
                    .max_w_1_3()
                    .truncate()
                    .text_size(CAPTION)
                    .text_color(theme.muted_foreground)
                    .child(detail),
            )
            .into_any_element()
    }

    /// Shows how many events are below the visible rows.
    fn render_new_events(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        (self.unseen > 0).then(|| {
            let text = format::count(self.unseen, "new event");
            h_flex()
                .absolute()
                .bottom_2()
                .left_0()
                .right_0()
                .justify_center()
                .child(
                    Button::new("new-events")
                        .outline()
                        .small()
                        // A click must not select the row below the button.
                        .occlude()
                        .bg(cx.theme().background)
                        .icon(IconName::ArrowDown)
                        .label(text)
                        .on_click(cx.listener(|this, _, window, cx| this.select(None, window, cx))),
                )
                .into_any_element()
        })
    }
}
