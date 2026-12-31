//! The page for a value without a tool.

use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, StatefulInteractiveElement as _, Styled as _,
    Window,
    component::{Sizable as _, button::Button, v_flex},
    div,
};
use kogu_tool::{Clipping, Input};
use kogu_ui::{assets::IconName, elements::Placeholder};

use crate::catalog::{Catalog, Recognizer, icon_of};

/// What the user wants to do with the value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartEvent {
    /// Open a tool with an input.
    Open(&'static str, Input),
}

/// Shows the tools for a value.
pub struct Start {
    focus: FocusHandle,
    recognizer: Entity<Recognizer>,
    clipping: Option<Clipping>,
}

impl EventEmitter<StartEvent> for Start {}

impl Start {
    pub fn new(catalog: Catalog, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let recognizer = cx.new(|_| Recognizer::new(catalog));
        cx.observe(&recognizer, |_, _, cx| cx.notify()).detach();
        Self {
            focus: cx.focus_handle(),
            recognizer,
            clipping: None,
        }
    }

    /// Shows the tools for a value, for example for a dropped file.
    pub fn show(&mut self, clipping: Clipping, _: &mut Window, cx: &mut Context<Self>) {
        self.recognizer
            .update(cx, |this, cx| this.ask(clipping.clone(), cx));
        self.clipping = Some(clipping);
        cx.notify();
    }

    pub fn recognizer(&self) -> &Entity<Recognizer> {
        &self.recognizer
    }

    /// Moves the keyboard focus to the field for the value.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
    }
}

impl Render for Start {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let recognizer = self.recognizer.read(cx);
        let is_unknown = self.clipping.is_some() && !recognizer.is_asking();
        let found = recognizer.found().to_vec();
        let placeholder = Placeholder::new(IconName::ClipboardPaste, "Drop a file");
        let placeholder = if is_unknown && found.is_empty() {
            placeholder.explanation("No tool knows the value. Find a tool with ⌘K.")
        } else {
            placeholder.explanation("Kogu shows the tools for it.")
        };
        let rows = found.into_iter().map(|found| {
            let info = found.tool.info();
            let label = format!("{}: {}", info.name, found.recognition.description);
            Button::new(info.id)
                .outline()
                .small()
                .icon(icon_of(info))
                .label(label)
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(StartEvent::Open(info.id, found.recognition.input.clone()));
                }))
        });
        div()
            .id("start")
            .track_focus(&self.focus)
            .size_full()
            .child(
                placeholder
                    .action(v_flex().id("found").role(Role::List).gap_2().children(rows))
                    .render(cx),
            )
    }
}
