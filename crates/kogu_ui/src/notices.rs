//! Messages in the corner of the window.

use std::time::Duration;

use gpui_kit::{
    App, IntoElement as _, ParentElement as _, Rems, SharedString, Styled as _, Window,
    component::{
        Sizable as _, StyledExt as _, WindowExt as _,
        button::Button,
        notification::{Notification, NotificationType},
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, rems, text,
};

use crate::{elements::code, theme::CAPTION};

/// The time that a message with a command stays visible.
const COMMAND_TIME: Duration = Duration::from_secs(8);
/// The part of a message that a notification shows.
const MESSAGE_LIMIT: usize = 240;
const LINE_LIMIT: usize = 3;
const DETAILS_WIDTH: f32 = 640.;
/// The line height of the notifications of GPUI Kit.
const LINE_HEIGHT: Rems = rems(1.25);

/// The identity of the messages. A new message replaces the previous one.
struct Notice;

/// Informs the user about a failure. The message stays until the user closes
/// it.
pub fn show_error(
    title: impl Into<SharedString>,
    message: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) {
    let (title, message) = (title.into(), message.into());
    let notice = notice(NotificationType::Error, title.clone(), excerpt(&message)).autohide(false);
    let is_complete = excerpt(&message) == message.trim();
    let notice = if is_complete {
        notice
    } else {
        notice.action(move |_, _, cx| {
            let (title, message) = (title.clone(), message.clone());
            Button::new("details")
                .outline()
                .small()
                .label("Show details")
                .on_click(cx.listener(move |notice, _, window, cx| {
                    notice.dismiss(window, cx);
                    show_details(title.clone(), message.clone(), window, cx);
                }))
        })
    };
    window.push_notification(notice, cx);
}

/// Informs the user about something that is not a failure.
pub fn inform(
    title: impl Into<SharedString>,
    message: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) {
    window.push_notification(
        notice(NotificationType::Info, title, message.into().to_string()),
        cx,
    );
}

/// Informs the user about a finished operation, with a command that continues
/// it.
pub fn offer(
    title: impl Into<SharedString>,
    label: &'static str,
    run: impl Fn(&mut Window, &mut App) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let notice = notice(NotificationType::Success, title, String::new())
        .action(move |_, _, cx| {
            let run = run.clone();
            Button::new("continue")
                .outline()
                .small()
                .label(label)
                .on_click(cx.listener(move |notice, _, window, cx| {
                    notice.dismiss(window, cx);
                    let run = run.clone();
                    window.defer(cx, move |window, cx| run(window, cx));
                }))
        })
        .timeout(Some(COMMAND_TIME));
    window.push_notification(notice, cx);
}

fn notice(kind: NotificationType, title: impl Into<SharedString>, message: String) -> Notification {
    let message = (!message.is_empty()).then(|| message.into());
    notification(Some(title.into()), message)
        .id::<Notice>()
        .with_type(kind)
}

/// Creates a notification with texts for VoiceOver.
///
/// The `title` and the `message` of the library are texts without a node.
pub(crate) fn notification(
    title: Option<SharedString>,
    message: Option<SharedString>,
) -> Notification {
    Notification::new().content(move |_, _, _| {
        let line = || div().text_sm().line_height(LINE_HEIGHT);
        v_flex()
            .when_some(title.clone(), |this, title| {
                this.child(line().font_semibold().child(text!(title)))
            })
            .when_some(message.clone(), |this, message| {
                this.child(line().child(text!(message)))
            })
            .into_any_element()
    })
}

/// Shows a complete message.
fn show_details(title: SharedString, message: SharedString, window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, _, cx| {
        dialog
            .title(title.clone())
            .w(px(DETAILS_WIDTH))
            .child(code(message.clone(), cx).text_size(CAPTION))
    });
}

/// Returns the beginning of a message.
fn excerpt(message: &str) -> String {
    let text = message.trim();
    let lines: Vec<&str> = text.lines().take(LINE_LIMIT).collect();
    let mut excerpt = lines.join("\n");
    if let Some((end, _)) = excerpt.char_indices().nth(MESSAGE_LIMIT) {
        excerpt.truncate(end);
    }
    if excerpt.len() < text.len() {
        excerpt.push('…');
    }
    excerpt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_excerpt_is_short() {
        assert_eq!(excerpt("  one\n"), "one");
        assert_eq!(excerpt("a\nb\nc\nd"), "a\nb\nc…");
        assert_eq!(
            excerpt(&"あ".repeat(300)).chars().count(),
            MESSAGE_LIMIT + 1
        );
    }
}
