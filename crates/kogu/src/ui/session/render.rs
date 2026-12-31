//! The arrangement of the view.

use gpui_kit::{
    AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Render, Role, StatefulInteractiveElement as _, Styled as _, Window,
    base::{ElementExt as _, TestSupportExt as _},
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        resizable::{h_resizable, resizable_panel, v_resizable},
        spinner::Spinner,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, relative,
};
use kogu_tool::{Field, Input, Kind, Problem, Tone, Value, format};
use kogu_ui::{
    assets::IconName,
    elements::{Placeholder, caption, code, quiet_icon},
    theme::{BODY, tone_color},
};

use super::{Phase, SessionView, log::clock_minutes};
use crate::{
    actions::{RunTool, StopTool, WINDOW_CONTEXT, dispatch},
    catalog::icon_of,
};

/// The narrowest view that shows the content next to the list.
const SIDE_WIDTH: Pixels = px(820.);
const MIN_COLUMN: Pixels = px(260.);
const MIN_ROW: Pixels = px(110.);
/// The width of the fields. A longer line is hard to read.
const FIELDS_WIDTH: Pixels = px(720.);
/// The part of the height that the fields can use above the events.
const FIELDS_SHARE: f32 = 0.5;
/// The part of a long value that the view shows while the tool is active.
const VALUE_CHARACTERS: usize = 120;

/// Shows a problem and the next step.
pub(super) fn problem_line(id: &'static str, problem: &Problem, cx: &App) -> AnyElement {
    let hint = (!problem.hint.is_empty()).then(|| {
        div()
            .text_color(cx.theme().muted_foreground)
            .child(problem.hint.clone())
    });
    h_flex()
        .id(id)
        .test_support()
        .role(Role::Alert)
        .aria_label(
            format!("{} {}", problem.message, problem.hint)
                .trim()
                .to_owned(),
        )
        .items_start()
        .gap_1p5()
        .text_size(BODY)
        .child(
            Icon::new(IconName::CircleX)
                .small()
                .flex_none()
                .mt_0p5()
                .text_color(tone_color(Tone::Bad, cx)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(problem.message.clone())
                .children(hint),
        )
        .into_any_element()
}

/// Returns the value of a field for the time in which the user cannot change it, or
/// `None` for an empty value. The text never contains a secret.
fn value_text(field: &Field, input: &Input) -> Option<String> {
    let text = match (input.value(field.id)?, &field.kind) {
        (Value::Text(text), Kind::Secret) if !text.is_empty() => "Hidden".to_owned(),
        (Value::Text(text), _) => {
            let line = text.lines().next().unwrap_or_default();
            let start: String = line.chars().take(VALUE_CHARACTERS).collect();
            if start.len() < text.len() {
                format!("{start}…")
            } else {
                start
            }
        }
        (Value::Paths(paths), _) => {
            let first = paths.first()?.display().to_string();
            match paths.len() {
                1 => first,
                count => format!("{first} and {} more", count - 1),
            }
        }
        (Value::Picture(bytes), _) => {
            format!("Pasted image, {}", format::bytes(bytes.len() as u64))
        }
        (_, Kind::Choice { choices, .. }) => {
            let choice = input.choice(field.id);
            let choice = choices.iter().find(|other| other.id == choice)?;
            choice.label.to_owned()
        }
        (_, Kind::Switch { .. }) => if input.is_on(field.id) { "On" } else { "Off" }.to_owned(),
        (_, Kind::Number { .. }) => input.number(field.id).to_string(),
        // The value of a header can be a password.
        (_, Kind::Pairs { .. }) => {
            let names: Vec<&str> = input.pairs(field.id).map(|(name, _)| name).collect();
            names.join(", ")
        }
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

impl SessionView {
    /// Returns the last state of the tool, such as `Connected since 10:42`.
    pub fn state_text(&self) -> String {
        let state = self.state.as_ref();
        match self.phase {
            Phase::Starting(_) => "Starting…".to_owned(),
            Phase::Stopping(true) => "Stopping…".to_owned(),
            Phase::Active => state.map_or_else(
                || "Active".to_owned(),
                |(title, time)| {
                    let title = title.trim_end_matches('.');
                    format!("{title} since {}", clock_minutes(*time))
                },
            ),
            // A tool that ended without the user explains the reason.
            Phase::Idle | Phase::Stopping(false) if self.problem.is_some() => String::new(),
            Phase::Idle | Phase::Stopping(false) => {
                state.map_or_else(String::new, |(title, _)| match self.ended_alone {
                    true => title.to_string(),
                    false => "Stopped".to_owned(),
                })
            }
        }
    }

    /// Shows the values that the tool uses now.
    fn render_values(&self, cx: &App) -> AnyElement {
        let values = self
            .tool
            .fields(&self.input)
            .into_iter()
            .filter_map(|field| {
                let text = value_text(&field, &self.input)?;
                let row = h_flex()
                    .min_w_0()
                    .max_w_full()
                    .gap_1p5()
                    .child(caption(field.label, cx).flex_none())
                    .child(code(text, cx).text_size(BODY).min_w_0().truncate());
                Some(row)
            });
        h_flex()
            .id("session-values")
            .test_support()
            .flex_wrap()
            .flex_none()
            .gap_x_5()
            .gap_y_1()
            .px_4()
            .pt_3()
            .child(quiet_icon(IconName::LockKeyhole, cx).xsmall())
            .children(values)
            .into_any_element()
    }

    fn render_fields(&self, cx: &App) -> AnyElement {
        if self.is_locked() {
            return self.render_values(cx);
        }
        v_flex()
            .flex_none()
            .max_h(relative(FIELDS_SHARE))
            .child(div().flex_none().w_full().child(self.options.clone()))
            .child(
                v_flex()
                    .min_h_0()
                    .w_full()
                    .max_w(FIELDS_WIDTH)
                    .child(self.inputs.clone()),
            )
            .into_any_element()
    }

    /// Shows the button that starts or stops the tool, and the state of the tool.
    fn render_state(&self, cx: &App) -> AnyElement {
        let button = if self.is_locked() {
            let labels = self.labels(&self.input);
            Button::new("stop-session")
                .outline()
                .icon(IconName::CircleStop)
                .label(labels.stop)
                .disabled(matches!(self.phase, Phase::Stopping(_)))
                .tooltip_with_action(labels.stop, &StopTool, Some(WINDOW_CONTEXT))
                .on_click(dispatch(StopTool))
        } else {
            let labels = self.labels(&self.form.read(cx).input(cx));
            Button::new("start-session")
                .primary()
                .icon(IconName::Play)
                .label(labels.start)
                .tooltip_with_action(labels.start, &RunTool, Some(WINDOW_CONTEXT))
                .on_click(dispatch(RunTool))
        };
        let is_waiting = matches!(self.phase, Phase::Starting(true) | Phase::Stopping(true));
        let text = if self.phase == Phase::Starting(false) {
            String::new()
        } else {
            self.state_text()
        };
        let icon = match self.phase {
            _ if is_waiting => Some(Spinner::new().small().into_any_element()),
            Phase::Active => {
                let color = tone_color(Tone::Good, cx);
                let icon = Icon::new(IconName::CircleCheck).small().text_color(color);
                Some(icon.into_any_element())
            }
            _ => None,
        };
        h_flex()
            .flex_none()
            .gap_3()
            .px_4()
            .py_3()
            .child(button.small().flex_none())
            .when(!text.is_empty(), |this| {
                this.child(
                    h_flex()
                        .id("session-state")
                        .test_support()
                        .role(Role::Status)
                        .aria_label(text.clone())
                        .min_w_0()
                        .gap_1p5()
                        .text_size(BODY)
                        .children(icon)
                        .child(div().min_w_0().truncate().child(text)),
                )
            })
            .into_any_element()
    }

    fn render_events(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if self.log.is_empty() && !self.is_locked() {
            let info = self.tool.info();
            return Placeholder::new(icon_of(info), info.summary)
                .render(cx)
                .into_any_element();
        }
        let is_wide = self.width.is_none_or(|width| width >= SIDE_WIDTH);
        let (list, detail) = (self.render_list(cx), self.render_detail(cx));
        let panels = [list, detail].map(|content| {
            let least = if is_wide { MIN_COLUMN } else { MIN_ROW };
            resizable_panel()
                .size_range(least..Pixels::MAX)
                .child(content)
        });
        if is_wide {
            h_resizable("event-columns")
                .with_state(&self.columns)
                .children(panels)
                .into_any_element()
        } else {
            v_resizable("event-rows")
                .with_state(&self.rows)
                .children(panels)
                .into_any_element()
        }
    }
}

impl Render for SessionView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.weak_entity();
        let border = cx.theme().border;
        // The form shows a problem with a place at its field.
        let problem = self
            .problem
            .as_ref()
            .filter(|problem| problem.place.is_none() || !self.form.read(cx).shows(problem))
            .map(|problem| {
                let line = problem_line("session-problem", problem, cx);
                div().flex_none().px_4().pb_3().child(line)
            });
        let events = self.render_events(cx);
        v_flex()
            .id("session")
            .test_support()
            .size_full()
            .min_w_0()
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
            .child(self.render_fields(cx))
            .child(self.render_state(cx))
            .children(problem)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .border_t_1()
                    .border_color(border)
                    .child(events),
            )
            .children(self.shows_composer().then(|| self.render_composer(cx)))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use kogu_tool::Pair;

    use super::*;

    #[test]
    fn the_values_contain_no_secret() {
        let input = Input::new("")
            .with("token", "hunter2")
            .with("url", "first\nsecond")
            .with("empty", "")
            .with("headers", vec![Pair::new("Authorization", "hunter2")]);
        let text = |field| value_text(&field, &input);
        assert_eq!(text(Field::secret("token", "")).as_deref(), Some("Hidden"));
        assert_eq!(text(Field::line("url", "")).as_deref(), Some("first…"));
        assert_eq!(text(Field::line("empty", "")), None);
        let headers = Field::pairs("headers", "", &[], &[]);
        assert_eq!(text(headers).as_deref(), Some("Authorization"));
    }

    #[test]
    fn the_values_name_the_first_path() {
        let paths: Vec<PathBuf> = vec!["/tmp/a".into(), "/tmp/b".into()];
        let input = Input::new("").with("files", paths);
        let field = Field::paths("files", "", kogu_tool::Wants::Files);
        let text = value_text(&field, &input);
        assert_eq!(text.as_deref(), Some("/tmp/a and 1 more"));
    }
}
