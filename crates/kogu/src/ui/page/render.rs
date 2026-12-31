//! The arrangement of the fields and of the result.

use gpui_kit::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Render, Role, StatefulInteractiveElement as _, Styled as _, Window,
    base::{ElementExt as _, TestSupportExt as _},
    component::{
        ActiveTheme as _, Sizable as _,
        button::Button,
        h_flex,
        progress::Progress,
        resizable::{h_resizable, resizable_panel, v_resizable},
        spinner::Spinner,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use kogu_tool::{Problem, Trigger};
use kogu_ui::{
    assets::IconName,
    elements::{Placeholder, caption, quiet_icon},
    theme::{BODY, CAPTION},
};

use super::{Outcome, Page};
use crate::{
    actions::{LoadExample, RunTool, dispatch},
    catalog::icon_of,
};

/// The width of the fields above a result.
const FIELDS_WIDTH: Pixels = px(720.);
/// The narrowest page that shows the fields next to the result.
const SIDE_WIDTH: Pixels = px(820.);
const MIN_COLUMN: Pixels = px(300.);
const MIN_ROW: Pixels = px(140.);
/// The opacity of an earlier result while the tool runs.
const EARLIER: f32 = 0.45;

/// How the fields and the result share the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Arrangement {
    /// The fields need little space above the result.
    Above,
    /// The fields are to the left of the result.
    Side,
    /// The fields and the result share the height.
    Stack,
}

impl Arrangement {
    fn new(large_fields: usize, width: Option<Pixels>) -> Self {
        match large_fields {
            0 => Self::Above,
            1 if width.is_none_or(|width| width >= SIDE_WIDTH) => Self::Side,
            _ => Self::Stack,
        }
    }
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.weak_entity();
        let border = cx.theme().border;
        let result = self.render_result(cx);
        let fields = || div().size_full().child(self.inputs.clone());
        let content = match Arrangement::new(self.state.large_fields, self.width) {
            Arrangement::Above => v_flex()
                .size_full()
                .child(
                    div()
                        .flex_none()
                        .w_full()
                        .max_w(FIELDS_WIDTH)
                        .child(self.inputs.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .border_t_1()
                        .border_color(border)
                        .child(result),
                )
                .into_any_element(),
            Arrangement::Side => h_resizable("columns")
                .with_state(&self.columns)
                .child(
                    resizable_panel()
                        .size_range(MIN_COLUMN..Pixels::MAX)
                        .child(fields()),
                )
                .child(
                    resizable_panel()
                        .size_range(MIN_COLUMN..Pixels::MAX)
                        .child(result),
                )
                .into_any_element(),
            Arrangement::Stack => v_resizable("rows")
                .with_state(&self.rows)
                .child(
                    resizable_panel()
                        .size_range(MIN_ROW..Pixels::MAX)
                        .child(fields()),
                )
                .child(
                    resizable_panel()
                        .size_range(MIN_ROW..Pixels::MAX)
                        .child(result),
                )
                .into_any_element(),
        };
        v_flex()
            .id("page")
            .test_support()
            .size_full()
            .min_w_0()
            .text_size(BODY)
            .on_prepaint(move |bounds, window, cx| {
                // The page can be closed.
                let _ = this.update(cx, |this, cx| {
                    if this.width != Some(bounds.size.width) {
                        this.width = Some(bounds.size.width);
                        // GPUI ignores a notification while it draws.
                        cx.on_next_frame(window, |_, _, cx| cx.notify());
                    }
                });
            })
            .children(self.tool.info().contacts.map(|contacts| {
                h_flex()
                    .flex_none()
                    .justify_end()
                    .gap_1p5()
                    .px_4()
                    .pt_2()
                    .child(quiet_icon(IconName::Globe, cx).xsmall())
                    .child(caption(contacts, cx).min_w_0())
            }))
            .child(div().flex_none().w_full().child(self.options.clone()))
            .child(div().flex_1().min_h_0().child(content))
    }
}

impl Page {
    fn render_result(&self, cx: &mut Context<Self>) -> AnyElement {
        if matches!(self.state.trigger, Trigger::Session { .. }) {
            return self.session.clone().into_any_element();
        }
        let is_slow = self.is_slow(cx);
        let content = match &self.outcome {
            Outcome::Report(_) => div()
                .size_full()
                .when(is_slow, |this| this.opacity(EARLIER))
                .child(self.report.clone())
                .into_any_element(),
            // The space of a result that arrives soon stays empty.
            Outcome::Nothing if self.runner.read(cx).is_active() => div().into_any_element(),
            Outcome::Nothing => self.render_introduction(cx),
            Outcome::Problem(problem) => div()
                .size_full()
                .when(is_slow, |this| this.opacity(EARLIER))
                .child(self.render_problem(problem, cx))
                .into_any_element(),
            Outcome::Stopped if is_slow => div().into_any_element(),
            Outcome::Stopped => Placeholder::new(IconName::CircleStop, "Stopped")
                .explanation("The tool did not finish, so it has no result.")
                .action(
                    Button::new("run-again")
                        .outline()
                        .small()
                        .label("Run again")
                        .on_click(dispatch(RunTool)),
                )
                .render(cx)
                .into_any_element(),
        };
        div()
            .id("result")
            .test_support()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(content)
            .when(is_slow, |this| this.child(self.render_progress(cx)))
            .into_any_element()
    }

    /// Describes the tool before its first result.
    fn render_introduction(&self, cx: &App) -> AnyElement {
        let info = self.tool.info();
        let placeholder = Placeholder::new(icon_of(info), info.summary);
        let placeholder = match self.state.trigger {
            Trigger::Request { label } | Trigger::Again { label } if self.state.is_complete => {
                placeholder.action(
                    Button::new("run-first")
                        .outline()
                        .small()
                        .label(label)
                        .on_click(dispatch(RunTool)),
                )
            }
            _ if self.state.has_example => placeholder.action(
                Button::new("try-example")
                    .outline()
                    .small()
                    .icon(IconName::Sparkles)
                    .label("Try an example")
                    .on_click(dispatch(LoadExample)),
            ),
            _ => placeholder,
        };
        placeholder.render(cx).into_any_element()
    }

    fn render_problem(&self, problem: &Problem, cx: &mut Context<Self>) -> AnyElement {
        let placeholder = Placeholder::new(IconName::CircleX, problem.message.clone());
        let placeholder = if problem.hint.is_empty() {
            placeholder
        } else {
            placeholder.explanation(problem.hint.clone())
        };
        let button = self.problem_place.clone().map(|label| {
            let problem = problem.clone();
            Button::new("go-to-problem")
                .outline()
                .small()
                .label(label)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let Some(field) = problem.field else { return };
                    this.form.update(cx, |form, cx| {
                        form.go_to(field, problem.place.clone(), window, cx);
                    });
                }))
        });
        let placeholder = match button {
            Some(button) => placeholder.action(button),
            None => placeholder,
        };
        div()
            .id("problem")
            .test_support()
            .role(Role::Alert)
            .aria_label(problem.message.clone())
            .size_full()
            .child(placeholder.render(cx))
            .into_any_element()
    }

    /// Shows that the tool runs. The strip covers the last lines, so the result does not
    /// move.
    fn render_progress(&self, cx: &App) -> AnyElement {
        let progress = self.runner.read(cx).progress();
        let text = match (&self.removal, progress) {
            (Some(removal), _) => removal.text(),
            (None, Some(progress)) if !progress.text.is_empty() => progress.text.clone(),
            _ => "Working…".to_owned(),
        };
        let share = progress.and_then(|progress| {
            let total = progress.total.filter(|total| *total > 0)?;
            Some((progress.done as f32 / total as f32 * 100.).min(100.))
        });
        h_flex()
            .id("progress")
            .test_support()
            .role(Role::Status)
            .aria_label(text.clone())
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .gap_2()
            .px_4()
            .py_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .child(Spinner::new().small())
            .child(div().min_w_0().truncate().text_size(CAPTION).child(text))
            .children(share.map(|share| {
                Progress::new("share")
                    .flex_1()
                    .value(share)
                    .accessibility_label("Progress")
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_large_fields_decide_the_arrangement() {
        let of = |fields, width| Arrangement::new(fields, Some(px(width)));
        assert_eq!(of(0, 400.), Arrangement::Above);
        assert_eq!(of(0, 1_200.), Arrangement::Above);
        assert_eq!(of(1, 820.), Arrangement::Side);
        assert_eq!(of(1, 819.), Arrangement::Stack);
        assert_eq!(of(2, 1_200.), Arrangement::Stack);
        assert_eq!(Arrangement::new(1, None), Arrangement::Side);
    }
}
