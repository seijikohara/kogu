//! The rows with names and values.

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Styled as _, Subscription, Window,
    base::TestSupportExt as _,
    component::{
        ActiveTheme as _, Sizable as _,
        checkbox::Checkbox,
        h_flex,
        input::{Enter, Input as InputBox, InputEvent, InputState},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    rems,
};
use kogu_tool::{Field, Input, Pair, Value};
use kogu_ui::{assets::IconName, elements::icon_button, theme::BODY};

use crate::{
    Form,
    control::Control,
    form::part,
    frame::{small_field, title},
    suggest::{SuggestionList, Suggestions},
};

/// The texts that the window offers for the names and for the values.
type Offers = [&'static [&'static str]; 2];

/// The names of the two cells in a row.
const CELLS: [&str; 2] = ["Name", "Value"];
/// The parts of the width for a name and for a value. A value is usually longer.
const WIDTHS: [f32; 2] = [2., 3.];

/// A row. The last row of a list is always empty, so the user can add another one.
struct Row {
    is_on: bool,
    cells: [Cell; 2],
}

struct Cell {
    state: Entity<InputState>,
    list: Option<SuggestionList>,
    _subscription: Subscription,
}

impl Row {
    fn new(
        id: &'static str,
        pair: Pair,
        offers: Offers,
        window: &mut Window,
        cx: &mut Context<Form>,
    ) -> Self {
        let mut index = 0;
        let cells = [pair.name, pair.value].map(|text| {
            let state = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(CELLS[index])
                    .default_value(text)
            });
            let subscription =
                cx.subscribe_in(&state, window, move |form, _, event, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        form.read_pairs(id, window, cx);
                    }
                });
            let list = Suggestions::create(&state, offers[index], window, cx);
            index += 1;
            Cell {
                state,
                list,
                _subscription: subscription,
            }
        });
        let is_on = pair.is_on;
        Self { is_on, cells }
    }

    fn empty(
        id: &'static str,
        offers: Offers,
        window: &mut Window,
        cx: &mut Context<Form>,
    ) -> Self {
        Self::new(id, Pair::new("", ""), offers, window, cx)
    }

    fn is_empty(&self, cx: &App) -> bool {
        let is_empty = |cell: &Cell| cell.state.read(cx).text().len() == 0;
        self.cells.iter().all(is_empty)
    }

    fn pair(&self, cx: &App) -> Pair {
        let text = |cell: &Cell| cell.state.read(cx).value().to_string();
        Pair {
            is_on: self.is_on,
            name: text(&self.cells[0]),
            value: text(&self.cells[1]),
        }
    }
}

pub(crate) struct PairsControl {
    offers: Offers,
    rows: Vec<Row>,
}

impl PairsControl {
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus_cell(0, 0, window, cx);
    }

    fn focus_cell(&self, row: usize, cell: usize, window: &mut Window, cx: &mut App) {
        if let Some(row) = self.rows.get(row) {
            row.cells[cell]
                .state
                .update(cx, |state, cx| state.focus(window, cx));
        }
    }

    /// Returns the rows that contain a text.
    fn pairs(&self, cx: &App) -> Vec<Pair> {
        let filled = self.rows.iter().filter(|row| !row.is_empty(cx));
        filled.map(|row| row.pair(cx)).collect()
    }
}

impl Form {
    pub(crate) fn create_pairs(
        &mut self,
        id: &'static str,
        offers: Offers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PairsControl {
        let pairs = match self.input.value(id) {
            Some(Value::Pairs(pairs)) => pairs.clone(),
            _ => Vec::new(),
        };
        let mut rows: Vec<_> = pairs
            .into_iter()
            .map(|pair| Row::new(id, pair, offers, window, cx))
            .collect();
        rows.push(Row::empty(id, offers, window, cx));
        PairsControl { offers, rows }
    }

    pub(crate) fn renew_pairs(
        &mut self,
        control: &mut PairsControl,
        field: &Field,
        offers: Offers,
        before: &Input,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // An unfinished row is not in the value, so only the values are comparable.
        if before.value(field.id) != self.input.value(field.id) {
            *control = self.create_pairs(field.id, offers, window, cx);
        } else if control.offers != offers {
            control.offers = offers;
            for row in &mut control.rows {
                for (cell, texts) in row.cells.iter_mut().zip(offers) {
                    cell.list = Suggestions::create(&cell.state, texts, window, cx);
                }
            }
        }
    }

    fn pairs_control(&mut self, id: &str) -> Option<&mut PairsControl> {
        let index = self.position(id)?;
        match &mut self.controls[index] {
            Control::Pairs(control) => Some(control),
            _ => None,
        }
    }

    /// Stores the rows after a change, and adds an empty row after a full one.
    fn read_pairs(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(control) = self.pairs_control(id) else {
            return;
        };
        let offers = control.offers;
        let pairs = control.pairs(cx);
        if control.rows.last().is_none_or(|row| !row.is_empty(cx)) {
            let row = Row::empty(id, offers, window, cx);
            if let Some(control) = self.pairs_control(id) {
                control.rows.push(row);
            }
            cx.notify();
        }
        self.change(id, Value::Pairs(pairs), cx);
    }

    fn turn_pair(
        &mut self,
        id: &'static str,
        index: usize,
        is_on: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(row) = self
            .pairs_control(id)
            .and_then(|control| control.rows.get_mut(index))
        {
            row.is_on = is_on;
            self.read_pairs(id, window, cx);
        }
    }

    fn remove_pair(
        &mut self,
        id: &'static str,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(control) = self.pairs_control(id)
            && index < control.rows.len()
        {
            control.rows.remove(index);
            control.focus_cell(index, 0, window, cx);
            self.read_pairs(id, window, cx);
        }
    }

    pub(crate) fn render_pairs(
        &self,
        field: &Field,
        control: &PairsControl,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let last = control.rows.len().saturating_sub(1);
        let rows: Vec<_> = control
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| render_row(field, index, row, index == last, cx))
            .collect();
        small_field(field.id)
            .child(title(field.label))
            .child(v_flex().gap_1().children(rows))
            .children(self.render_notes(field, cx))
            .into_any_element()
    }
}

fn render_row(
    field: &Field,
    index: usize,
    row: &Row,
    is_last: bool,
    cx: &mut Context<Form>,
) -> AnyElement {
    let id = field.id;
    let number = index + 1;
    let is_free = is_last && row.is_empty(cx);
    let mark = Checkbox::new(part(id, &format!("on-{index}")))
        .checked(row.is_on)
        .accessibility_label(format!("Use row {number}"))
        .on_click(cx.listener(move |form, is_on: &bool, window, cx| {
            form.turn_pair(id, index, *is_on, window, cx);
        }));
    let remove = icon_button(
        part(id, &format!("remove-{index}")),
        IconName::Trash,
        format!("Remove row {number}"),
    )
    .on_click(cx.listener(move |form, _, window, cx| form.remove_pair(id, index, window, cx)));
    let cells = row.cells.iter().enumerate().map(|(position, cell)| {
        let name = CELLS[position];
        let editor = InputBox::new(&cell.state)
            .id(part(id, &format!("{}-{index}", name.to_lowercase())))
            .aria_label(format!("{name} {number}"))
            .small()
            .font_family(cx.theme().mono_font_family.clone())
            .text_size(BODY)
            .when_some(cell.list.as_ref(), InputBox::list);
        div()
            .flex_basis(rems(0.))
            .flex_grow(WIDTHS[position])
            .min_w_0()
            .on_action(cx.listener(move |form, enter: &Enter, window, cx| {
                if enter.secondary {
                    form.submit(window, cx);
                } else if let Some(control) = form.pairs_control(id) {
                    let next = position + 1;
                    control.focus_cell(index + next / 2, next % 2, window, cx);
                }
            }))
            .child(editor)
    });
    let cells: Vec<_> = cells.collect();
    h_flex()
        .id(part(id, &format!("row-{index}")))
        .test_support()
        .gap_2()
        // The empty row keeps the space of the buttons, so all cells have the same width.
        .child(div().flex_none().w_4().children((!is_free).then_some(mark)))
        .children(cells)
        .child(
            div()
                .flex_none()
                .w_6()
                .children((!is_free).then_some(remove)),
        )
        .into_any_element()
}
