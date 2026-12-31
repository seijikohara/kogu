//! The page of a tool that stays active between two clicks.

use std::sync::Arc;

use gpui_kit::{Context, Entity, IntoElement, Render, Window};
use kogu_form::Form;
use kogu_tool::Tool;
use kogu_ui::elements::Placeholder;

use crate::catalog::icon_of;

/// The connection of a tool with [`kogu_tool::Trigger::Session`], and its events.
pub struct SessionView {
    tool: Arc<dyn Tool>,
    _form: Entity<Form>,
}

impl SessionView {
    pub fn new(tool: Arc<dyn Tool>, form: Entity<Form>, _: &mut Context<Self>) -> Self {
        Self { tool, _form: form }
    }
}

impl Render for SessionView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let info = self.tool.info();
        Placeholder::new(icon_of(info), info.summary).render(cx)
    }
}
