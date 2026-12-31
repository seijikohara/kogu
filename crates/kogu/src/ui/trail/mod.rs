//! The tools that the user connected with "Use in…", as the parts of a folding ruler.

mod ruler;

use std::time::Duration;

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, Context, EventEmitter, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, ScrollHandle,
    StatefulInteractiveElement as _, Styled as _, Task, Window,
    base::TestSupportExt as _,
    component::{ActiveTheme as _, StyledExt as _, h_flex, tooltip::Tooltip},
    div, ease_out_quint,
    prelude::FluentBuilder as _,
    rems,
};
use kogu_tool::Input;
use kogu_ui::theme::BODY;

use self::ruler::{Part, Tilt};
use crate::catalog::Catalog;

/// The number of the steps that the trail keeps.
const STEP_LIMIT: usize = 8;
/// The time in which a new part of the ruler opens.
const OPENING: Duration = Duration::from_millis(180);
/// The height of the strip. A part with its tilt uses about two thirds of it.
const HEIGHT: f32 = 3.;
/// The length of a part between its hinges. All parts have the same length, like the
/// parts of a real ruler.
const LENGTHS: (f32, f32) = (7., 10.5);
/// The space between a hinge and a name.
const NAME_MARGIN: f32 = 0.75;
/// The space beside the ruler. The end of the first part is below the edge of the fields.
const MARGIN: f32 = 1.5;

/// A tool and its values at the time when the user left it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub tool: &'static str,
    pub input: Input,
}

/// The user selected the step with the position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrailEvent(pub usize);

/// Shows the way of a value from tool to tool.
///
/// The component `Breadcrumb` shows only the steps up to the present one. The ruler also shows
/// the steps after it, and marks the present one.
pub struct Trail {
    catalog: Catalog,
    steps: Vec<Step>,
    /// The step that the user opened last.
    selected: usize,
    /// The tool in the window. It can be outside the trail.
    shown: Option<&'static str>,
    hovered: Option<usize>,
    /// Removes the animation of the last step after its end.
    opening: Option<Task<()>>,
    /// The number of all steps until now. It identifies the animation of a step.
    count: usize,
    scroll: ScrollHandle,
    focus: [FocusHandle; STEP_LIMIT],
}

impl EventEmitter<TrailEvent> for Trail {}

impl Trail {
    pub fn new(catalog: Catalog, cx: &App) -> Self {
        Self {
            catalog,
            steps: Vec::new(),
            selected: 0,
            shown: None,
            hovered: None,
            opening: None,
            count: 0,
            scroll: ScrollHandle::new(),
            focus: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
        }
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// Returns the position of the step in the window. `None` means that the window shows
    /// a tool outside the trail.
    pub fn present(&self) -> Option<usize> {
        let step = self.steps.get(self.selected)?;
        (self.shown == Some(step.tool)).then_some(self.selected)
    }

    /// Returns whether the last step still moves.
    pub fn is_opening(&self) -> bool {
        self.opening.is_some()
    }

    /// Follows the tool in the window. The start page is `None`.
    pub fn show(&mut self, tool: Option<&'static str>, cx: &mut Context<Self>) {
        self.shown = tool;
        cx.notify();
    }

    /// Adds the way from the present tool to another one. The steps after the present one
    /// disappear.
    pub fn connect(&mut self, from: Step, to: Step, cx: &mut Context<Self>) {
        let start = self.present().filter(|_| self.shown == Some(from.tool));
        self.steps.truncate(start.unwrap_or(0));
        self.steps.extend([from, to]);
        let old = self.steps.len().saturating_sub(STEP_LIMIT);
        self.steps.drain(..old);
        self.selected = self.steps.len() - 1;
        self.count += 1;
        self.opening = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(OPENING).await;
            // The window can be closed.
            let _ = this.update(cx, |this, cx| {
                this.opening = None;
                cx.notify();
            });
        }));
        self.show_present();
        cx.notify();
    }

    /// Returns to a step. `now` is the present tool, whose values stay in its step.
    /// Returns `None` if the window already shows the step.
    pub fn select(
        &mut self,
        position: usize,
        now: Option<Step>,
        cx: &mut Context<Self>,
    ) -> Option<Step> {
        if let (Some(present), Some(now)) = (self.present(), now) {
            if present == position {
                return None;
            }
            self.steps[present] = now;
        }
        let step = self.steps.get(position)?.clone();
        self.selected = position;
        self.show_present();
        cx.notify();
        Some(step)
    }

    /// Scrolls to the selected step in a narrow window.
    fn show_present(&self) {
        // The strip has a space before the first step and after the last one.
        let is_last = self.selected + 1 == self.steps.len();
        let position = match self.selected {
            0 => 0,
            selected if is_last => selected + 2,
            selected => selected + 1,
        };
        self.scroll.scroll_to_item(position);
    }

    fn render_step(
        &self,
        position: usize,
        name: &'static str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let is_present = self.present() == Some(position);
        let is_last = position + 1 == self.steps.len();
        let part = Part {
            tilt: if position.is_multiple_of(2) {
                Tilt::Down
            } else {
                Tilt::Up
            },
            has_hinge: position > 0,
            is_last,
            is_present,
            is_hovered: self.hovered == Some(position),
            has_ring: self.focus[position].is_focused(window) && window.last_input_was_keyboard(),
        };
        let label = if is_present {
            format!("{name}, present step")
        } else {
            name.to_owned()
        };
        let color = if is_present {
            theme.primary_foreground
        } else {
            theme.foreground
        };
        let text = div()
            .min_w_0()
            .truncate()
            .text_size(BODY)
            .text_color(color)
            .when(is_present, |this| this.font_semibold())
            .child(name);
        // The part opens from its hinge, and its name appears at the same time.
        let content = move |open: f32| {
            h_flex()
                .size_full()
                .justify_center()
                .px(rems(NAME_MARGIN))
                .child(part.element(open))
                .child(text.opacity(open))
        };
        let step = h_flex()
            .id(("step", position))
            .test_support()
            .track_focus(&self.focus[position])
            .role(Role::Button)
            .aria_label(label)
            .relative()
            .flex_1()
            .h_full()
            .min_w(rems(LENGTHS.0))
            .max_w(rems(LENGTHS.1))
            .when(!is_present, |this| {
                this.tooltip(move |window, cx| {
                    Tooltip::new(format!("Return to {name}")).build(window, cx)
                })
            })
            .on_hover(cx.listener(move |this, is_hovered: &bool, _, cx| {
                this.hovered = is_hovered.then_some(position);
                cx.notify();
            }))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(TrailEvent(position))));
        if is_last && self.is_opening() {
            let animation = Animation::new(OPENING).with_easing(ease_out_quint());
            let content = std::cell::Cell::new(Some(content));
            let content = div().size_full().with_animation(
                ("opening", self.count),
                animation,
                move |this, open| match content.take() {
                    Some(content) => this.child(content(open)),
                    None => this,
                },
            );
            step.child(content).into_any_element()
        } else {
            step.child(content(1.)).into_any_element()
        }
    }
}

impl Render for Trail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.steps.len() < 2 {
            return div().into_any_element();
        }
        let names: Vec<&'static str> = self
            .steps
            .iter()
            .filter_map(|step| Some(self.catalog.find(step.tool)?.info().name))
            .collect();
        let steps = names
            .into_iter()
            .enumerate()
            .map(|(position, name)| self.render_step(position, name, window, cx));
        let steps: Vec<AnyElement> = steps.collect();
        let space = || div().flex_none().w(rems(MARGIN));
        h_flex()
            .id("trail")
            .test_support()
            .role(Role::Group)
            .aria_label("Connected tools")
            .w_full()
            .h(rems(HEIGHT))
            .border_t_1()
            .border_color(cx.theme().border)
            .overflow_x_scroll()
            .track_scroll(&self.scroll)
            .child(space())
            .children(steps)
            .child(space())
            .into_any_element()
    }
}
