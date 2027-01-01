//! Copying and saving, with a message about the result.

use std::{path::Path, rc::Rc, time::Duration};

use gpui_kit::{
    App, AppContext as _, ClipboardItem, Global, IntoElement as _, ParentElement as _,
    SharedString, Styled as _, Window,
    base::TestTextExt as _,
    component::{
        Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        notification::{Notification, NotificationType},
    },
    div, text,
};
use kogu_tool::format;
use kogu_ui::{assets::IconName, elements::icon_button, notices, theme::BODY};

use crate::disk;

/// The time that the confirmation of a copy stays visible. It can cover other controls.
const COPY_MESSAGE_TIME: Duration = Duration::from_secs(2);

/// Writes a secret to the clipboard, and returns whether macOS accepted it.
type WriteSecret = Rc<dyn Fn(&str, &mut App) -> bool>;

/// Replaces the clipboard for secrets.
///
/// Without the global, a copy of a secret changes the clipboard of the user. A test must
/// set the global before it copies a secret.
#[derive(Clone)]
pub struct SecretClipboard(WriteSecret);

impl Global for SecretClipboard {}

impl SecretClipboard {
    pub fn new(write: impl Fn(&str, &mut App) -> bool + 'static) -> Self {
        Self(Rc::new(write))
    }
}

/// Copies a text, and confirms the copy with the name. The name must not be a secret.
pub fn copy_text(text: &str, name: &str, is_secret: bool, window: &mut Window, cx: &mut App) {
    if !is_secret {
        copy_item(ClipboardItem::new_string(text.to_owned()), name, window, cx);
        return;
    }
    let is_written = match cx.try_global::<SecretClipboard>().cloned() {
        Some(clipboard) => (clipboard.0)(text, cx),
        None => kogu_macos::copy_secret(text),
    };
    if is_written {
        confirm_copy(name, window, cx);
    } else {
        notices::show_error(
            format!("Could not copy {name}"),
            "macOS did not accept the text. Copy it again.",
            window,
            cx,
        );
    }
}

/// Creates a text in the background, and gives it to a function.
pub fn create_text(
    content: impl FnOnce() -> String + Send + 'static,
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(String, &mut Window, &mut App) + 'static,
) {
    let text = cx.background_spawn(async move { content() });
    let task = window.spawn(cx, async move |cx| {
        let text = text.await;
        cx.update(|window, cx| then(text, window, cx))
    });
    // The task fails only if the user closed the window.
    task.detach();
}

/// Copies an item, and confirms the copy with the name.
pub fn copy_item(item: ClipboardItem, name: &str, window: &mut Window, cx: &mut App) {
    cx.write_to_clipboard(item);
    confirm_copy(name, window, cx);
}

fn confirm_copy(name: &str, window: &mut Window, cx: &mut App) {
    /// The identity of the message. A new message replaces the previous one.
    struct Copied;
    let message = SharedString::from(format!("Copied {name}"));
    window.push_notification(
        Notification::new()
            .id::<Copied>()
            .with_type(NotificationType::Success)
            .timeout(Some(COPY_MESSAGE_TIME))
            .content(move |_, _, _| {
                // The tests read the message, and confirm that it contains no secret.
                let text = div().text_size(BODY).child(text!(message.clone()));
                text.test_text(message.clone()).into_any_element()
            }),
        cx,
    );
}

/// Asks for a place, and writes the file in the background. The function `content` also
/// runs in the background.
pub fn save<B: AsRef<[u8]>>(
    name: &str,
    is_secret: bool,
    content: impl FnOnce() -> B + Send + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    // The panel ignores a folder that does not exist.
    let folder = std::env::home_dir().unwrap_or_default().join("Downloads");
    let selection = cx.prompt_for_new_path(&folder, Some(name));
    let task = window.spawn(cx, async move |cx| {
        let path = match selection.await {
            Ok(Ok(Some(path))) => path,
            Ok(Err(error)) => {
                let title = "Could not open the save panel";
                return cx.update(|window, cx| {
                    notices::show_error(title, error.to_string(), window, cx);
                });
            }
            // The user canceled the panel, or macOS closed it with the window.
            Ok(Ok(None)) | Err(_) => return Ok(()),
        };
        let target = path.clone();
        let result = cx
            .background_spawn(async move { disk::write(&target, content().as_ref(), is_secret) })
            .await;
        let name = format::file_name(&path);
        cx.update(|window, cx| match result {
            Ok(()) => {
                let show = move |_: &mut Window, _: &mut App| {
                    kogu_macos::reveal_in_finder(std::slice::from_ref(&path));
                };
                notices::offer(format!("Saved {name}"), "Show in Finder", show, window, cx);
            }
            Err(error) => notices::show_error(
                format!("Could not save {name}"),
                format!("{error}. Select another folder, and save the file again."),
                window,
                cx,
            ),
        })
    });
    // The task fails only if the user closed the window.
    task.detach();
}

/// Returns the button that copies a part. The label contains the name of the part.
pub fn copy_button(name: &str) -> Button {
    icon_button("copy", IconName::Copy, format!("Copy {name}"))
}

/// Returns the button that saves a part.
pub fn save_button(name: &str) -> Button {
    text_button_for("save", "Save…", name)
}

/// Returns the button that uses a part in another tool.
pub fn use_button(name: &str) -> Button {
    text_button_for("use", "Use in…", name)
}

/// Returns the buttons for a file or a folder.
pub fn path_buttons(path: &Path) -> [Button; 2] {
    let name = format::file_name(path);
    let (file, text) = (path.to_path_buf(), path.to_path_buf());
    [
        icon_button(
            "reveal",
            IconName::FolderOpen,
            format!("Show {name} in Finder"),
        )
        .on_click(move |_, _, cx| {
            // A double click on the row must not follow a click on the button.
            cx.stop_propagation();
            kogu_macos::reveal_in_finder(std::slice::from_ref(&file));
        }),
        icon_button("copy-path", IconName::Copy, format!("Copy path of {name}")).on_click(
            move |_, window, cx| {
                cx.stop_propagation();
                copy_text(&text.to_string_lossy(), "the path", false, window, cx);
            },
        ),
    ]
}

/// Returns a button for a part with a name.
fn text_button_for(id: &'static str, label: &'static str, name: &str) -> Button {
    text_button(id, label, format!("{label}, {name}"))
}

/// Returns a button with a text. VoiceOver reads the name instead of the label, so the name
/// must contain the label.
pub fn text_button(id: &'static str, label: &'static str, name: impl Into<SharedString>) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .label(label)
        .accessibility_label(name)
}
