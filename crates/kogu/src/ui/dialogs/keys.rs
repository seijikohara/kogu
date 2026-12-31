//! The list of the keys.

use gpui_kit::{
    Action, AnyElement, App, InteractiveElement as _, IntoElement, KeyContext, Keystroke,
    ParentElement as _, Role, StatefulInteractiveElement as _, Styled as _, Window,
    base::TestSupportExt as _,
    component::{StyledExt as _, WindowExt as _, dialog::DialogEntrance, h_flex, kbd::Kbd, v_flex},
    div, rems,
};
use kogu_ui::{elements::caption, theme::BODY};

use super::dialog_width;
use crate::{
    actions::{BYTES_CONTEXT, WINDOW_CONTEXT},
    ui::commands::{COMMANDS, Section},
};

const WIDTH: f32 = 680.;
/// The lowest width of a column. A narrow window has one column.
const COLUMN_WIDTH: f32 = 16.;

/// The keys of the lists and of the start page. They have no command in the menus.
const LIST_KEYS: [(&str, &str); 5] = [
    ("Select a row", "↑ ↓"),
    ("Open the selected row", "⏎"),
    ("Close a list or a dialog", "⎋"),
    ("Add a line on the start page", "⇧⏎"),
    ("Go to the next control", "Tab"),
];

impl Section {
    fn title(self) -> &'static str {
        match self {
            Self::Values => "Values and tools",
            Self::Tool => "Open tool",
            Self::Hex => "Hex editor",
            Self::Window => "Window",
        }
    }
}

/// Shows all keys.
pub fn open(window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        return;
    }
    let focus = cx.focus_handle();
    let first = focus.clone();
    window.open_dialog(cx, move |dialog, window, cx| {
        let column = || v_flex().flex_1().min_w(rems(COLUMN_WIDTH)).gap_5();
        dialog
            .title("Keyboard shortcuts")
            .w(dialog_width(WIDTH, window))
            .entrance(DialogEntrance::FadeSlide)
            .on_ok(|_, _, _| false)
            .child(
                h_flex()
                    .id("keys")
                    .track_focus(&focus)
                    .flex_wrap()
                    .items_start()
                    .gap_x_8()
                    .gap_y_5()
                    .pt_2()
                    .pb_1()
                    .child(
                        column()
                            .child(commands(Section::Values, window, cx))
                            .child(commands(Section::Tool, window, cx))
                            .child(commands(Section::Hex, window, cx)),
                    )
                    .child(
                        column()
                            .child(commands(Section::Window, window, cx))
                            .child(lists(cx)),
                    ),
            )
    });
    // The library would focus the first button. A held Return, which opened the dialog, would
    // then press the button.
    first.focus(window, cx);
}

fn commands(section: Section, window: &Window, cx: &App) -> AnyElement {
    let rows = COMMANDS
        .iter()
        .filter(|command| command.section == section)
        .filter_map(|command| {
            let action = (command.action)();
            Some(row(command.label, key_text(action.as_ref(), window)?))
        });
    list(section.title(), rows.collect(), cx)
}

fn lists(cx: &App) -> AnyElement {
    let rows = LIST_KEYS.map(|(label, keys)| row(label, keys.to_owned()));
    list("Lists and fields", rows.into(), cx)
}

fn list(title: &'static str, rows: Vec<AnyElement>, cx: &App) -> AnyElement {
    v_flex()
        .id(title)
        .role(Role::List)
        .aria_label(title)
        .gap_1p5()
        .child(caption(title, cx).font_medium())
        .children(rows)
        .into_any_element()
}

/// Returns the keys of a command, such as `⇧⌘V`.
fn key_text(action: &dyn Action, window: &Window) -> Option<String> {
    // Some keys work only in the bytes of the hex editor.
    let context = KeyContext::parse(&format!("{WINDOW_CONTEXT} {BYTES_CONTEXT}")).ok()?;
    let binding = window.highest_precedence_binding_for_action_in_context(action, context)?;
    let keys = binding.keystrokes().iter().map(|key| {
        Kbd::format(&Keystroke {
            modifiers: *key.modifiers(),
            key: key.key().into(),
            key_char: None,
        })
    });
    Some(keys.collect::<Vec<_>>().join(" "))
}

/// Shows a command and its keys.
///
/// The component `DescriptionList` has no roles, so VoiceOver would not connect the keys to the
/// command.
fn row(label: &'static str, keys: String) -> AnyElement {
    h_flex()
        .id(label)
        .test_support()
        .role(Role::ListItem)
        .aria_label(format!("{label}: {keys}"))
        .gap_3()
        .text_size(BODY)
        .child(div().flex_1().min_w_0().child(label))
        .child(Kbd::label(keys))
        .into_any_element()
}
