//! Small elements that all parts of the window share.

use gpui_kit::{
    AnyElement, App, ClipboardItem, Div, ElementId, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    component::{
        ActiveTheme as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        notification::{Notification, NotificationType},
        spinner::Spinner,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, relative,
};

use crate::{
    assets::IconName,
    theme::{BODY, CAPTION, TITLE},
};

/// The widest line of an explanation.
const EXPLANATION_WIDTH: f32 = 440.;

/// Shows text in the font for code.
pub fn code(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .font_family(cx.theme().mono_font_family.clone())
        .child(text.into())
}

/// Shows secondary information.
pub fn caption(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_size(CAPTION)
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// Shows an icon in the color of secondary information.
pub fn quiet_icon(icon: IconName, cx: &App) -> Icon {
    Icon::new(icon)
        .small()
        .text_color(cx.theme().muted_foreground)
}

/// Shows a short state, such as `Expired`.
pub fn badge(text: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .flex_none()
        .max_w_64()
        .truncate()
        .px_1p5()
        .rounded_sm()
        .border_1()
        .border_color(color.opacity(0.4))
        .bg(color.opacity(0.08))
        .text_size(CAPTION)
        .text_color(color)
        .child(text.into())
}

/// Shows an explanation in the middle of a page without content.
pub struct Placeholder {
    icon: IconName,
    title: SharedString,
    explanation: Option<SharedString>,
    actions: Vec<AnyElement>,
}

impl Placeholder {
    pub fn new(icon: IconName, title: impl Into<SharedString>) -> Self {
        Self {
            icon,
            title: title.into(),
            explanation: None,
            actions: Vec::new(),
        }
    }

    /// Explains why the page is empty, or what the user can do.
    pub fn explanation(mut self, text: impl Into<SharedString>) -> Self {
        self.explanation = Some(text.into());
        self
    }

    /// Adds a button.
    pub fn action(mut self, button: impl IntoElement) -> Self {
        self.actions.push(button.into_any_element());
        self
    }

    pub fn render(self, cx: &App) -> Div {
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .p_6()
            .child(
                Icon::new(self.icon)
                    .size_8()
                    .text_color(cx.theme().muted_foreground.opacity(0.6)),
            )
            .child(
                v_flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .text_size(TITLE)
                            .font_semibold()
                            .text_center()
                            .child(self.title),
                    )
                    .children(self.explanation.map(|text| {
                        div()
                            .max_w(px(EXPLANATION_WIDTH))
                            .text_size(BODY)
                            .line_height(relative(1.5))
                            .text_center()
                            .text_color(cx.theme().muted_foreground)
                            .child(text)
                    })),
            )
            .when(!self.actions.is_empty(), |this| {
                this.child(h_flex().gap_2().pt_1().children(self.actions))
            })
    }
}

/// Shows that a page reads its content.
pub fn reading(text: impl Into<SharedString>, cx: &App) -> Div {
    h_flex()
        .size_full()
        .items_center()
        .justify_center()
        .gap_2()
        .text_size(BODY)
        .text_color(cx.theme().muted_foreground)
        .child(Spinner::new().small())
        .child(text.into())
}

/// Shows an important state above the content of a page.
pub fn banner(icon: IconName, color: Hsla, content: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .flex_none()
        .min_h_10()
        .gap_2()
        .px_4()
        .py_1p5()
        .border_b_1()
        .border_color(cx.theme().border)
        .bg(color.opacity(0.08))
        .text_size(BODY)
        .child(Icon::new(icon).small().text_color(color))
        .child(content)
}

/// Shows the title and the commands of a page or of a part of it.
pub fn header(title: impl Into<SharedString>, cx: &App) -> Div {
    let title = title.into();
    h_flex()
        .flex_none()
        .h_10()
        .gap_2()
        .px_4()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .id(title.clone())
                .role(Role::Heading)
                .text_size(BODY)
                .font_semibold()
                .child(title),
        )
}

/// Returns a button with only an icon. The tooltip and VoiceOver use `label`.
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: IconName,
    label: impl Into<SharedString>,
) -> Button {
    let label = label.into();
    Button::new(id)
        .ghost()
        .small()
        .icon(Icon::new(icon))
        .accessibility_label(label.clone())
        .tooltip(label)
}

/// Copies a text, and confirms the copy.
pub fn copy(text: impl Into<String>, name: &str, window: &mut Window, cx: &mut App) {
    struct Copied;
    cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
    window.push_notification(
        Notification::new()
            .id::<Copied>()
            .with_type(NotificationType::Success)
            .message(format!("Copied {name}")),
        cx,
    );
}
