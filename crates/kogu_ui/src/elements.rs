//! Small elements that all parts of the window share.

use gpui_kit::{
    App, ClipboardItem, Div, ElementId, InteractiveElement, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled, Window,
    base::{TestSupportExt as _, TestTextExt as _},
    component::{
        ActiveTheme as _, Icon, Sizable as _, StyledExt as _, WindowExt as _,
        alert::{Alert, AlertVariant},
        button::{Button, ButtonVariants as _},
        empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle},
        h_flex,
        notification::{Notification, NotificationType},
        radio::{Radio, RadioGroup},
        spinner::Spinner,
    },
    div,
    prelude::FluentBuilder as _,
    px, relative,
};
use kogu_tool::Tone;

use crate::{
    assets::IconName,
    theme::{BODY, CAPTION, TITLE},
};

/// The widest line of an explanation.
const EXPLANATION_WIDTH: f32 = 440.;
/// The line height of a message.
const LINE: f32 = 1.5;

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

/// Explains in the middle of a page why the page has no content, or what the user can do.
/// The caller adds the buttons.
pub fn empty(
    icon: IconName,
    title: impl Into<SharedString>,
    explanation: Option<SharedString>,
) -> Empty {
    let media = EmptyMedia::new()
        .with_variant(EmptyMediaVariant::Icon)
        .child(Icon::new(icon));
    Empty::new().size_full().header(
        EmptyHeader::new()
            .max_w(px(EXPLANATION_WIDTH))
            .media(media)
            .title(EmptyTitle::new().text_size(TITLE).child(title.into()))
            .when_some(explanation, |this, text| {
                this.description(EmptyDescription::new().text_size(BODY).child(text))
            }),
    )
}

/// Shows a message with a meaning. The text must also name the meaning.
pub fn alert(
    id: impl Into<ElementId>,
    tone: Tone,
    text: impl Into<SharedString>,
) -> impl IntoElement + Styled {
    let text = text.into();
    named(id, message(tone, text.clone()), text)
}

/// Shows a message with a meaning across the width of a page or of a list.
pub fn strip(
    id: impl Into<ElementId>,
    tone: Tone,
    text: impl Into<SharedString>,
) -> impl IntoElement + Styled {
    let text = text.into();
    let message = message(tone, text.clone());
    named(id, message.banner().border_0().border_b_1().px_4(), text)
}

fn message(tone: Tone, text: SharedString) -> Alert {
    let (variant, icon) = match tone {
        Tone::Plain => (AlertVariant::Default, IconName::Info),
        Tone::Good => (AlertVariant::Success, IconName::CircleCheck),
        Tone::Caution => (AlertVariant::Warning, IconName::TriangleAlert),
        Tone::Bad => (AlertVariant::Error, IconName::CircleX),
    };
    Alert::new("alert", text)
        .with_variant(variant)
        .icon(Icon::new(icon).small())
        .small()
        .text_size(BODY)
        .line_height(relative(LINE))
}

/// Gives a message an ID for the tests. VoiceOver reads the text of the component.
fn named(id: impl Into<ElementId>, alert: Alert, text: SharedString) -> impl IntoElement + Styled {
    let element = div().id(id).test_support().flex_none().w_full();
    element.child(alert).test_text(text)
}

/// Shows that a page reads its content. The component `Spinner` has no text.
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

/// Shows a choice of a few values in a row. `values` has the identifier and the label of each
/// value.
///
/// The component `RadioGroup` has no name for VoiceOver. The group around it adds the name.
pub fn choice(
    name: impl Into<SharedString>,
    id: impl Into<SharedString>,
    values: impl IntoIterator<Item = (SharedString, SharedString)>,
    selected: Option<usize>,
    select: impl Fn(&usize, &mut Window, &mut App) + 'static,
) -> impl IntoElement + InteractiveElement {
    let id = id.into();
    let radios = values
        .into_iter()
        .map(|(id, label)| Radio::new(id).label(label).small().text_size(BODY));
    div()
        .id(SharedString::from(format!("{id}-choice")))
        .test_support()
        .flex_none()
        .role(Role::Group)
        .aria_label(name)
        .child(
            RadioGroup::horizontal(id)
                .selected_index(selected)
                .children(radios)
                .on_change(select),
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
