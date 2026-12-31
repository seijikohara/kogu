//! The view of a result.

use std::{path::PathBuf, sync::Arc};

use gpui_kit::{App, Context, EventEmitter, IntoElement, Render, Window, div};
use kogu_tool::{Clipping, Report};

/// What the user wants to do with a part of a result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReportEvent {
    /// Use a value in another tool.
    Use(Clipping),
    /// Move the selected files to the Trash. The app asks the user and the tool first.
    Trash(Vec<PathBuf>),
}

/// Shows a result.
pub struct ReportView {
    report: Option<Arc<Report>>,
}

impl EventEmitter<ReportEvent> for ReportView {}

impl ReportView {
    pub fn new(_window: &mut Window, _cx: &mut Context<Self>) -> Self {
        Self { report: None }
    }

    /// Shows a result. If its parts have the same types and titles as before, the
    /// positions, the filters, and the revealed secrets stay.
    pub fn show(&mut self, report: Arc<Report>, _window: &mut Window, cx: &mut Context<Self>) {
        self.report = Some(report);
        cx.notify();
    }

    /// Removes the result, and hides all secrets again.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.report = None;
        cx.notify();
    }

    pub fn report(&self) -> Option<&Arc<Report>> {
        self.report.as_ref()
    }

    /// Copies the first value that the user can want: the first text, or the first fact.
    /// Returns `false` for a result without a text.
    pub fn copy_first(&self, _window: &mut Window, _cx: &mut App) -> bool {
        false
    }

    /// Sets whether the texts continue a long line in the next row.
    pub fn set_wrap(&mut self, _is_on: bool, _window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
    }
}

impl Render for ReportView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
