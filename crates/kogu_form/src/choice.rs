//! The choice of one of several values.

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement as _, SharedString, Subscription, Window,
    component::select::{SearchableVec, SelectEvent, SelectItem, SelectState},
};
use kogu_tool::{Choice, Field, Value};
use kogu_ui::elements::choice;

use crate::{Form, form::part};

/// The most values in a row of radio buttons.
const MAX_RADIOS: usize = 4;
/// The most characters in all labels of a row of radio buttons. A longer row leaves no space
/// for the other options in a narrow window.
const MAX_RADIO_LETTERS: usize = 32;
/// The number of values from which a list has a search field.
const SEARCHABLE: usize = 8;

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
pub(crate) fn has_radios(choices: &[Choice]) -> bool {
    let letters: usize = choices
        .iter()
        .map(|choice| choice.label.chars().count())
        .sum();
    choices.len() <= MAX_RADIOS && letters <= MAX_RADIO_LETTERS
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

    pub(crate) fn render_radios(
        &self,
        field: &Field,
        choices: &'static [Choice],
        focus: &FocusHandle,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = field.id;
        let values = choices
            .iter()
            .map(|choice| (part(id, choice.id), choice.label.into()));
        let selected = position(choices, self.input.choice(id));
        let select = cx.listener(move |form, index: &usize, _, cx| {
            if let Some(choice) = choices.get(*index) {
                form.change(id, Value::Choice(choice.id), cx);
            }
        });
        choice(field.label, id, values, selected, select)
            .track_focus(focus)
            .into_any_element()
    }
}
