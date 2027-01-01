//! The choices, the switches, and the numbers in one row.

use gpui_kit::{
    AnyElement, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Role, StatefulInteractiveElement as _, Styled as _, Window,
    component::{
        ActiveTheme as _, Sizable as _, h_flex, input::NumberInput, select::Select, switch::Switch,
        tooltip::Tooltip, v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    rems,
};
use kogu_tool::{Choice, Field, Value};
use kogu_ui::theme::BODY;

use crate::{Form, control::Control, form::part, number::NumberControl};

/// The space for a character of a label in a list, in rems. It fits capital letters.
const LETTER: f32 = 0.55;
/// The space for the borders and the arrow of a list, in rems.
const LIST_FRAME: f32 = 2.75;
/// The widest button of a list, in rems. A longer label ends with an ellipsis.
const MAX_LIST: f32 = 18.;
/// The space for a digit of a number, in rems.
const DIGIT: f32 = 0.5;
/// The space for the buttons of a number, in rems.
const NUMBER_FRAME: f32 = 4.;

/// The row above the inputs. It is empty for a tool without options.
pub struct Options {
    form: Entity<Form>,
}

impl Options {
    pub fn new(form: Entity<Form>, cx: &mut Context<Self>) -> Self {
        cx.observe(&form, |_, _, cx| cx.notify()).detach();
        Self { form }
    }
}

impl Render for Options {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self.form.update(cx, |form, cx| form.render_options(cx));
        div().children(content)
    }
}

impl Form {
    fn render_options(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mut options = Vec::new();
        let mut problem = None;
        for (field, control) in self.fields.iter().zip(&self.controls) {
            if let Some(option) = self.render_option(field, control, cx) {
                options.push(option);
                problem = problem.or_else(|| self.render_problem(field.id, cx));
            }
        }
        if options.is_empty() {
            return None;
        }
        let row = h_flex()
            .flex_wrap()
            .gap_x_4()
            .gap_y_2()
            .text_size(BODY)
            .children(options);
        let content = v_flex()
            .id("options")
            .px_4()
            .py_2()
            .gap_2()
            .child(row)
            .children(problem);
        Some(Self::submits(content, cx).into_any_element())
    }

    fn render_option(
        &self,
        field: &Field,
        control: &Control,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = field.id;
        let option = match control {
            Control::Radios { choices, focus } => self.render_radios(field, choices, focus, cx),
            Control::List(control) => Select::new(&control.state)
                .id(id)
                .small()
                .w(rems(list_width(control.choices)))
                .search_placeholder("Search")
                .accessibility_label(field.label)
                .into_any_element(),
            Control::Switch(focus) => div()
                .track_focus(focus)
                .child(
                    Switch::new(id)
                        .small()
                        .checked(self.input.is_on(id))
                        .accessibility_label(field.label)
                        .on_change(cx.listener(move |form, is_on: &bool, _, cx| {
                            form.change(id, Value::Switch(*is_on), cx);
                        })),
                )
                .into_any_element(),
            Control::Number(control) => render_number(field, control, cx),
            _ => return None,
        };
        let help = field.help;
        let label = div()
            .id(part(id, "label"))
            .role(Role::Label)
            .aria_value(field.label)
            .text_color(cx.theme().muted_foreground)
            .child(field.label)
            .when(!help.is_empty(), |this| {
                this.aria_description(help)
                    .tooltip(move |window, cx| Tooltip::new(help).build(window, cx))
            });
        let row = h_flex().flex_none().gap_2().child(label).child(option);
        Some(row.into_any_element())
    }
}

fn render_number(field: &Field, control: &NumberControl, cx: &mut Context<Form>) -> AnyElement {
    let digits = control.digits();
    #[expect(clippy::cast_precision_loss, reason = "a number has at most 20 digits")]
    let width = (digits as f32).mul_add(DIGIT, NUMBER_FRAME);
    Form::submits_on_return(div(), cx)
        .w(rems(width))
        .font_family(cx.theme().mono_font_family.clone())
        .child(
            NumberInput::new(&control.state)
                .small()
                .accessibility_label(field.label),
        )
        .into_any_element()
}

/// Returns the width of a list in rems. The width does not change with the selection, so
/// the other options stay in their positions.
fn list_width(choices: &[Choice]) -> f32 {
    let letters = choices.iter().map(|choice| choice.label.chars().count());
    #[expect(
        clippy::cast_precision_loss,
        reason = "a label has only a few characters"
    )]
    let letters = letters.max().unwrap_or_default() as f32;
    letters.mul_add(LETTER, LIST_FRAME).min(MAX_LIST)
}
