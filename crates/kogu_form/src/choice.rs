//! The choice of one of several values.

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement as _, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window,
    base::{Radio, RadioGroup},
    component::{
        ActiveTheme as _, StyledExt as _,
        select::{SearchableVec, SelectEvent, SelectItem, SelectState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use kogu_tool::{Choice, Field, Value};

use crate::{Form, form::part};

/// The most values in a row of segments.
const MAX_SEGMENTS: usize = 4;
/// The most characters in all labels of a row of segments. A longer row leaves no space
/// for the other options in a narrow window.
const MAX_SEGMENT_LETTERS: usize = 32;
/// The number of values from which a list has a search field.
const SEARCHABLE: usize = 8;

/// The focus of each segment.
pub(crate) type SegmentControl = Vec<FocusHandle>;

pub(crate) struct ListControl {
    pub state: Entity<SelectState<SearchableVec<Item>>>,
    pub choices: &'static [Choice],
    _subscription: Subscription,
}

/// A row in the list of a choice.
#[derive(Clone)]
pub(crate) struct Item(Choice);

impl SelectItem for Item {
    type Value = &'static str;

    fn title(&self) -> SharedString {
        self.0.label.into()
    }

    fn value(&self) -> &Self::Value {
        &self.0.id
    }
}

/// Returns whether all values of a choice fit next to each other.
pub(crate) fn has_segments(choices: &[Choice]) -> bool {
    let letters: usize = choices
        .iter()
        .map(|choice| choice.label.chars().count())
        .sum();
    choices.len() <= MAX_SEGMENTS && letters <= MAX_SEGMENT_LETTERS
}

/// Returns the position of a value.
pub(crate) fn position(choices: &[Choice], id: &str) -> Option<usize> {
    choices.iter().position(|choice| choice.id == id)
}

impl ListControl {
    pub fn set(&self, id: &'static str, window: &mut Window, cx: &mut App) {
        if self.state.read(cx).selected_value() != Some(&id) {
            self.state
                .update(cx, |state, cx| state.set_selected_value(&id, window, cx));
        }
    }
}

impl Form {
    pub(crate) fn create_list(
        &mut self,
        field: &Field,
        choices: &'static [Choice],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ListControl {
        let id = field.id;
        let items = SearchableVec::new(choices.iter().copied().map(Item).collect::<Vec<_>>());
        let state = cx.new(|cx| {
            SelectState::new(items, None, window, cx).searchable(choices.len() >= SEARCHABLE)
        });
        let subscription = cx.subscribe(&state, move |form, _, event, cx| {
            if let SelectEvent::Confirm(Some(choice)) = event {
                form.change(id, Value::Choice(choice), cx);
            }
        });
        let control = ListControl {
            state,
            choices,
            _subscription: subscription,
        };
        control.set(self.input.choice(id), window, cx);
        control
    }

    pub(crate) fn render_segments(
        &self,
        field: &Field,
        choices: &'static [Choice],
        control: &SegmentControl,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let form = cx.weak_entity();
        let id = field.id;
        let selected = self.input.choice(id);
        let theme = cx.theme();
        let (border, mark, surface, hover) = (
            theme.border,
            theme.primary,
            theme.secondary,
            theme.secondary_hover,
        );
        let ring = theme.ring;
        let segments = choices.iter().zip(control).enumerate();
        let segments = segments
            .flat_map(|(index, (choice, focus))| {
                let is_selected = choice.id == selected;
                let value = choice.id;
                let form = form.clone();
                let line = div().flex_none().h_full().w(px(1.)).bg(border);
                let segment = Radio::new(part(id, value))
                    .checked(is_selected)
                    .track_focus(focus)
                    .set_position(index + 1, choices.len())
                    .accessibility_label(choice.label)
                    .on_change(move |_, _, _, cx| {
                        let change = |form: &mut Self, cx: &mut Context<Self>| {
                            form.change(id, Value::Choice(value), cx);
                        };
                        // The form can be closed.
                        let _ = form.update(cx, change);
                    })
                    .relative()
                    .flex()
                    .items_center()
                    .h_full()
                    .px_2()
                    .border_1()
                    .border_color(gpui_kit::transparent_black())
                    .focus_visible(|style| style.border_color(ring))
                    .map(|this| {
                        if is_selected {
                            this.bg(surface).font_semibold()
                        } else {
                            this.hover(|style| style.bg(hover))
                        }
                    })
                    .child(choice.label)
                    .children(is_selected.then(|| {
                        // The line marks the selection like a tab.
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .right_0()
                            .h(px(2.))
                            .bg(mark)
                    }));
                let line = (index > 0).then(|| line.into_any_element());
                line.into_iter().chain([segment.into_any_element()])
            })
            .collect::<Vec<_>>();
        RadioGroup::new(id)
            .aria_label(field.label)
            .flex()
            .h_6()
            .border_1()
            .border_color(cx.theme().input)
            .rounded(cx.theme().radius)
            .overflow_hidden()
            .children(segments)
            .into_any_element()
    }
}
