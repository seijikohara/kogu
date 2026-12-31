//! The tools that the user connected with "Use in…".

use gpui_kit::{
    AnyElement, Context, EventEmitter, IntoElement, ParentElement as _, Render, Styled as _,
    Window,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
    },
    div,
};
use kogu_tool::Input;

use crate::catalog::Catalog;

/// The number of the steps that the trail keeps.
const STEP_LIMIT: usize = 8;

/// A tool and its values at the time when the user left it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub tool: &'static str,
    pub input: Input,
}

/// Return to a step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrailEvent(pub Step);

/// Shows the way of a value from tool to tool.
pub struct Trail {
    catalog: Catalog,
    steps: Vec<Step>,
    selected: usize,
}

impl EventEmitter<TrailEvent> for Trail {}

impl Trail {
    pub fn new(catalog: Catalog) -> Self {
        Self {
            catalog,
            steps: Vec::new(),
            selected: 0,
        }
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// Adds the way from one tool to another. The steps after the selected one disappear.
    pub fn connect(&mut self, from: Step, to: Step, cx: &mut Context<Self>) {
        let continues = self
            .steps
            .get(self.selected)
            .is_some_and(|step| step.tool == from.tool);
        if continues {
            self.steps.truncate(self.selected);
        } else {
            self.steps.clear();
        }
        self.steps.extend([from, to]);
        let old = self.steps.len().saturating_sub(STEP_LIMIT);
        self.steps.drain(..old);
        self.selected = self.steps.len() - 1;
        cx.notify();
    }

    fn select(&mut self, position: usize, cx: &mut Context<Self>) {
        self.selected = position;
        cx.emit(TrailEvent(self.steps[position].clone()));
        cx.notify();
    }
}

impl Render for Trail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.steps.len() < 2 {
            return div().into_any_element();
        }
        let steps = self
            .steps
            .iter()
            .enumerate()
            .filter_map(|(position, step)| {
                let name = self.catalog.find(step.tool)?.info().name;
                Some(
                    Button::new(("step", position))
                        .ghost()
                        .small()
                        .label(name)
                        .selected(position == self.selected)
                        .on_click(cx.listener(move |this, _, _, cx| this.select(position, cx)))
                        .into_any_element(),
                )
            });
        let steps: Vec<AnyElement> = steps.collect();
        h_flex()
            .flex_none()
            .gap_1()
            .px_4()
            .py_1p5()
            .border_t_1()
            .border_color(cx.theme().border)
            .children(steps)
            .into_any_element()
    }
}
