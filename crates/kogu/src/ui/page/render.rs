//! The arrangement of the fields and of the result.

use gpui_kit::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Render, Role, StatefulInteractiveElement as _, Styled as _, Window,
    base::{ElementExt as _, TestSupportExt as _},
    component::{
        ActiveTheme as _, Icon, Sizable as _,
        button::Button,
        empty::EmptyContent,
        h_flex,
        progress::Progress,
        resizable::{h_resizable, resizable_panel, v_resizable},
        spinner::Spinner,
        status_bar::StatusBar,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use kogu_tool::{Problem, Tone, Trigger};
use kogu_ui::{
    assets::IconName,
    elements::{caption, empty, quiet_icon},
    theme::{BODY, CAPTION, tone_color},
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
/// The opacity of a result that belongs to earlier values, or that waits for the next one.
const EARLIER: f32 = 0.45;
/// Explains a faint result.
const OUTDATED: &str = "The result belongs to earlier values.";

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
        let hex = self.hex(cx).cloned();
        let fields = || div().size_full().child(self.inputs.clone());
        let content = match Arrangement::new(self.state.large_fields, self.width) {
            _ if self.is_session() => self.session.clone().into_any_element(),
            _ if hex.is_some() => div().size_full().children(hex.clone()).into_any_element(),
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
            // The view of a connection also hides the options while the tool is active.
            .when(!self.is_session() && hex.is_none(), |this| {
                this.child(div().flex_none().w_full().child(self.options.clone()))
            })
            .child(div().flex_1().min_h_0().child(content))
    }
}

impl Page {
    fn render_result(&self, cx: &mut Context<Self>) -> AnyElement {
        let is_slow = self.is_slow(cx);
        let is_faint = is_slow || self.is_outdated;
        let content = match &self.outcome {
            Outcome::Report(_) => div()
                .size_full()
                .when(is_faint, |this| this.opacity(EARLIER))
                .child(self.report.clone())
                .into_any_element(),
            // The space of a result that arrives soon stays empty.
            Outcome::Nothing if self.runner.read(cx).is_active() => div().into_any_element(),
            Outcome::Nothing => self.render_introduction(),
            Outcome::Problem(problem) => div()
                .size_full()
                .when(is_faint, |this| this.opacity(EARLIER))
                .child(Self::render_problem(problem))
                .into_any_element(),
            Outcome::Stopped if is_slow => div().into_any_element(),
            Outcome::Stopped => {
                let explanation = "The tool did not finish, so it has no result.";
                let run = Button::new("run-again")
                    .outline()
                    .small()
                    .label("Run again")
                    .on_click(dispatch(RunTool));
                empty(IconName::CircleStop, "Stopped", Some(explanation.into()))
                    .content(EmptyContent::new().child(run))
                    .into_any_element()
            }
        };
        div()
            .id("result")
            .test_support()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .children(self.is_outdated.then(|| self.render_outdated(is_slow, cx)))
            .child(div().flex_1().min_h_0().w_full().child(content))
            .when(is_slow, |this| this.child(self.render_progress(cx)))
            .into_any_element()
    }

    /// Explains why the result is faint. While the tool runs, a second run has no use.
    ///
    /// The component `Alert` accepts only a text, and the button here gets the new result.
    fn render_outdated(&self, is_slow: bool, cx: &App) -> impl IntoElement + use<> {
        let run = self.run_label().filter(|_| !is_slow).map(|label| {
            Button::new("run-changed")
                .outline()
                .small()
                .label(label)
                .on_click(dispatch(RunTool))
        });
        let color = tone_color(Tone::Caution, cx);
        h_flex()
            .id("earlier")
            .test_support()
            .role(Role::Status)
            .aria_label(OUTDATED)
            .flex_none()
            .min_h_10()
            .gap_2()
            .px_4()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(color.opacity(0.08))
            .text_size(BODY)
            .child(Icon::new(IconName::TriangleAlert).small().text_color(color))
            .child(div().flex_1().min_w_0().child(OUTDATED))
            .children(run)
    }

    /// Describes the tool before its first result.
    fn render_introduction(&self) -> AnyElement {
        let info = self.tool.info();
        let button = match self.state.trigger {
            Trigger::Request { label } | Trigger::Again { label } if self.state.is_complete => {
                let run = Button::new("run-first").label(label);
                Some(run.on_click(dispatch(RunTool)))
            }
            _ if self.state.has_example => {
                let example = Button::new("try-example")
                    .icon(IconName::Sparkles)
                    .label("Try an example");
                Some(example.on_click(dispatch(LoadExample)))
            }
            _ => None,
        };
        empty(icon_of(info), info.summary, None)
            .when_some(button, |this, button| {
                this.content(EmptyContent::new().child(button.outline().small()))
            })
            .into_any_element()
    }

    /// Shows a problem. If it has a place, the form also shows the message and a link.
    fn render_problem(problem: &Problem) -> AnyElement {
        let hint = (!problem.hint.is_empty()).then(|| problem.hint.clone().into());
        div()
            .id("problem")
            .test_support()
            .role(Role::Alert)
            .aria_label(problem.message.clone())
            .size_full()
            .child(empty(IconName::CircleX, problem.message.clone(), hint))
            .into_any_element()
    }

    /// Shows that the tool runs. The strip covers the last lines, so the result does not
    /// move.
    fn render_progress(&self, cx: &App) -> AnyElement {
        let progress = self.runner.read(cx).progress();
        let is_waiting = self.runner.read(cx).is_waiting();
        let text = match (&self.removal, progress) {
            (Some(removal), _) => removal.text(),
            (None, _) if is_waiting => "Kogu waits for the end of an earlier run.".to_owned(),
            (None, Some(progress)) if !progress.text.is_empty() => progress.text.clone(),
            _ => "Working…".to_owned(),
        };
        let share = progress.and_then(|progress| {
            let total = progress.total.filter(|total| *total > 0)?;
            Some((progress.done as f32 / total as f32 * 100.).min(100.))
        });
        let bar = StatusBar::new()
            .px_4()
            .py_2()
            .text_size(CAPTION)
            .text_color(cx.theme().foreground)
            .child(Spinner::new().small())
            .child(div().min_w_0().truncate().child(text.clone()))
            .children(share.map(|share| {
                Progress::new("share")
                    .flex_1()
                    .value(share)
                    // The color of the ruler belongs to the buttons and to the selection.
                    .color(cx.theme().muted_foreground)
                    .accessibility_label("Progress")
            }));
        div()
            .id("progress")
            .test_support()
            .role(Role::Status)
            .aria_label(text)
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .child(bar)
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
