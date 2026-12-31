//! Names and values.

use std::collections::HashSet;

use gpui_kit::{
    AnyElement, Context, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _, TextRun,
    Window,
    base::{TestSupportExt as _, TestTextExt as _},
    component::{
        ActiveTheme as _, Icon, Sizable as _, button::Button, h_flex, label::Label, v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, relative, rems,
};
use kogu_tool::{Fact, Facts};
use kogu_ui::{
    assets::IconName,
    elements::{caption, icon_button},
    theme::{BODY, tone_color, tone_icon},
};

use crate::{
    actions::{copy_text, text_button},
    section::{Content as _, Header, Host, PartOf, Section},
};

/// The text in place of a secret. Its length does not depend on the secret.
pub const HIDDEN: &str = "••••••••••••";
/// The widest column of names, as a part of the width of the view.
const NAME_SHARE: f32 = 0.35;
const LINE_HEIGHT: f32 = 1.5;

pub struct FactsSection {
    facts: PartOf<Facts>,
    host: Host,
    /// The names of the secrets that the user sees.
    revealed: HashSet<String>,
    /// The rows contain the controls, so a row with the focus shows them.
    rows: Vec<FocusHandle>,
}

impl Section for FactsSection {
    type Content = Facts;

    fn new(facts: PartOf<Facts>, host: Host, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            facts,
            host,
            revealed: HashSet::new(),
            rows: Vec::new(),
        };
        this.create_rows(cx);
        this
    }

    fn update(&mut self, facts: PartOf<Facts>, _: &mut Window, cx: &mut Context<Self>) {
        self.facts = facts;
        self.create_rows(cx);
        cx.notify();
    }

    fn header(&self, _: &mut Window, _: &mut Context<Self>) -> Header {
        Header {
            title: self.facts.title(),
            ..Header::default()
        }
    }
}

impl FactsSection {
    fn create_rows(&mut self, cx: &mut Context<Self>) {
        self.rows
            .resize_with(self.facts.facts.len(), || cx.focus_handle());
    }

    /// Returns the width of the longest name.
    fn name_width(&self, window: &Window) -> Pixels {
        let style = window.text_style();
        let size = BODY.to_pixels(window.rem_size());
        let widths = self.facts.facts.iter().map(|fact| {
            let name = SharedString::from(fact.name.replace('\n', " "));
            let run = TextRun {
                len: name.len(),
                font: style.font(),
                color: style.color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window.text_system().shape_line(name, size, &[run], None);
            line.width
        });
        widths.fold(px(0.), Pixels::max).ceil()
    }

    fn toggle(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(fact) = self.facts.facts.get(index) else {
            return;
        };
        if !self.revealed.remove(&fact.name) {
            self.revealed.insert(fact.name.clone());
        }
        cx.notify();
    }

    fn render_value(&self, fact: &Fact, cx: &Context<Self>) -> AnyElement {
        let is_hidden = fact.is_secret && !self.revealed.contains(&fact.name);
        if is_hidden {
            return div()
                .text_color(cx.theme().muted_foreground)
                .child(HIDDEN)
                .test_text(HIDDEN)
                .into_any_element();
        }
        Label::new(fact.value.clone())
            .id("value")
            // A copy of a selection has no mark for clipboard managers.
            .selectable(!fact.is_secret)
            .min_w_0()
            .max_w_full()
            .font_family(cx.theme().mono_font_family.clone())
            .line_height(relative(LINE_HEIGHT))
            .text_color(tone_color(fact.tone, cx))
            .into_any_element()
    }

    fn render_eye(&self, index: usize, fact: &Fact, cx: &Context<Self>) -> Button {
        let (icon, verb) = if self.revealed.contains(&fact.name) {
            (IconName::EyeOff, "Hide")
        } else {
            (IconName::Eye, "Show")
        };
        icon_button("reveal", icon, format!("{verb} {}", fact.name))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle(index, cx)))
    }

    fn render_actions(
        &self,
        index: usize,
        fact: &Fact,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let has_focus = self.rows[index].contains_focused(window, cx);
        h_flex()
            .flex_none()
            // A control without opacity still accepts the focus.
            .when(!has_focus, |this| {
                this.opacity(0.)
                    .group_hover("fact", |style| style.opacity(1.))
            })
            .child(
                icon_button("copy", IconName::Copy, format!("Copy {}", fact.name)).on_click(
                    cx.listener(move |this, _, window, cx| {
                        if let Some(fact) = this.facts.facts.get(index) {
                            copy_text(&fact.value, &fact.name, fact.is_secret, window, cx);
                        }
                    }),
                ),
            )
            .child(
                text_button(
                    "use",
                    "Use in…",
                    format!("Use {} in another tool…", fact.name),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(fact) = this.facts.facts.get(index) {
                        this.host.use_text(fact.value.as_str(), fact.is_secret, cx);
                    }
                })),
            )
            .into_any_element()
    }

    fn render_row(
        &self,
        index: usize,
        name_width: Pixels,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let fact = &self.facts.facts[index];
        let theme = cx.theme();
        let icon = tone_icon(fact.tone).map(|icon| {
            Icon::new(icon)
                .small()
                .flex_none()
                .text_color(tone_color(fact.tone, cx))
        });
        let note = (!fact.note.is_empty()).then(|| {
            caption(fact.note.clone(), cx)
                .min_w_0()
                .test_text(fact.note.clone())
        });
        // The controls are higher than a line. The padding puts the first line of the
        // texts in the middle of the controls.
        let padding = rems((1.5 - BODY.0 * LINE_HEIGHT) / 2.);
        h_flex()
            .id(("fact", index))
            .test_support()
            .role(Role::Group)
            .aria_label(fact.name.clone())
            .track_focus(&self.rows[index])
            .group("fact")
            .items_start()
            .gap_4()
            .pl_4()
            .pr_2()
            .py_1()
            .when(index > 0, |this| this.border_t_1())
            .border_color(theme.border)
            .hover(|style| style.bg(theme.list_hover))
            .child(
                div()
                    .flex_none()
                    .w(name_width)
                    .max_w(relative(NAME_SHARE))
                    .py(padding)
                    .text_color(theme.muted_foreground)
                    .child(fact.name.clone())
                    .test_text(fact.name.clone()),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .flex_wrap()
                    .gap_x_2()
                    .py(padding)
                    .children(icon)
                    .child(self.render_value(fact, cx))
                    .children(note),
            )
            .children(
                fact.is_secret
                    .then(|| self.render_eye(index, fact, cx).flex_none()),
            )
            .child(self.render_actions(index, fact, window, cx))
    }
}

impl Render for FactsSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name_width = self.name_width(window);
        v_flex()
            .text_size(BODY)
            .line_height(relative(LINE_HEIGHT))
            .children(
                (0..self.facts.facts.len())
                    .map(|index| self.render_row(index, name_width, window, cx)),
            )
    }
}
