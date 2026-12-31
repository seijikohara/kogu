//! The arrangement of the editor.

use gpui_kit::{
    AnyElement, App, Context, Entity, ExternalPaths, InteractiveElement, IntoElement,
    ParentElement as _, Pixels, Render, Role, StatefulInteractiveElement as _, Styled as _, Window,
    base::{ElementExt as _, TestSupportExt as _},
    component::{
        ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Escape, Input as InputBox},
        progress::Progress,
        spinner::Spinner,
        v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px, relative,
};
use kogu_tool::{Tone, format};
use kogu_ui::{
    assets::IconName,
    elements::{caption, icon_button, quiet_icon},
    theme::{BODY, CAPTION, tone_color},
};

use super::{HexView, Side, columns::Columns, search::Bar, segments::segments};
use crate::actions::{
    BYTES_CONTEXT, Find, FindNext, FindPrevious, GoTo, HEX_CONTEXT, RedoBytes, Save, SaveAs,
    StopTool, UndoBytes, WINDOW_CONTEXT, dispatch,
};

/// The widths of the panel with the values. A 64-bit number has 20 digits.
const PANEL_WIDTHS: (Pixels, Pixels) = (px(300.), px(380.));
/// The part of the height for the panel below the bytes.
const PANEL_SHARE: f32 = 0.4;
/// The space of the grid without characters.
const GRID_MARGIN: Pixels = px(28.);

/// Adds the commands of the editor to the window. macOS disables their menu items for
/// other tools.
pub(crate) fn add_commands<E: InteractiveElement>(element: E, view: &Entity<HexView>) -> E {
    let run = |command: fn(&mut HexView, &mut Window, &mut Context<HexView>)| {
        let view = view.clone();
        move |window: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| command(view, window, cx));
        }
    };
    let (save, save_as) = (run(HexView::save), run(HexView::save_as));
    let find = run(|view, window, cx| view.open_bar(Bar::Find, window, cx));
    let next = run(|view, window, cx| view.find(true, window, cx));
    let previous = run(|view, window, cx| view.find(false, window, cx));
    let go_to = run(|view, window, cx| view.open_bar(Bar::GoTo, window, cx));
    let undo = run(|view, _, cx| view.undo(cx));
    let redo = run(|view, _, cx| view.redo(cx));
    element
        .on_action(move |_: &UndoBytes, window, cx| undo(window, cx))
        .on_action(move |_: &RedoBytes, window, cx| redo(window, cx))
        .on_action(move |_: &Save, window, cx| save(window, cx))
        .on_action(move |_: &SaveAs, window, cx| save_as(window, cx))
        .on_action(move |_: &Find, window, cx| find(window, cx))
        .on_action(move |_: &FindNext, window, cx| next(window, cx))
        .on_action(move |_: &FindPrevious, window, cx| previous(window, cx))
        .on_action(move |_: &GoTo, window, cx| go_to(window, cx))
}

impl HexView {
    /// Returns the width of the panel next to 16 bytes in a row, or `None` if the panel
    /// has to be below the bytes.
    fn panel_width(&self) -> Option<Pixels> {
        let row = self.character * Columns::new(self.length(), usize::MAX).width() as f32;
        let free = self.width.unwrap_or(Pixels::MAX) - row - GRID_MARGIN;
        (free >= PANEL_WIDTHS.0).then(|| free.min(PANEL_WIDTHS.1))
    }

    fn render_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let name = self.file.as_ref().map(super::OpenFile::name);
        let path = self.path().map(|path| path.display().to_string());
        let (is_changed, is_busy) = (self.is_changed(), self.is_busy());
        // Another file replaces the one that opens now.
        let can_open = !is_busy || self.is_opening();
        let window = Some(WINDOW_CONTEXT);
        let changes = self.file.as_ref().map_or(0, |file| file.changes.len());
        let state = if is_changed {
            format::count(changes, "change")
        } else {
            format::bytes(self.length())
        };
        h_flex()
            .id("hex-header")
            .flex_none()
            .h_10()
            .gap_1()
            .pl_4()
            .pr_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .id("hex-name")
                    .test_support()
                    .aria_label(path.unwrap_or_default())
                    .min_w_0()
                    .truncate()
                    .text_size(BODY)
                    .children(name),
            )
            .child(caption(state, cx).flex_none().px_1())
            .child(div().flex_1())
            .child(
                icon_button("hex-undo", IconName::Undo2, "Undo")
                    .disabled(!self.can_undo())
                    .tooltip_with_action("Undo", &UndoBytes, Some(BYTES_CONTEXT))
                    .on_click(dispatch(UndoBytes)),
            )
            .child(
                icon_button("hex-redo", IconName::Redo2, "Redo")
                    .disabled(!self.can_redo())
                    .tooltip_with_action("Redo", &RedoBytes, Some(BYTES_CONTEXT))
                    .on_click(dispatch(RedoBytes)),
            )
            .child(
                icon_button("hex-find", IconName::Search, "Find")
                    .tooltip_with_action("Find…", &Find, window)
                    .on_click(dispatch(Find)),
            )
            .child(
                icon_button("hex-go-to", IconName::MapPin, "Go to a position")
                    .tooltip_with_action("Go to…", &GoTo, window)
                    .on_click(dispatch(GoTo)),
            )
            .child(
                icon_button("hex-open", IconName::FolderOpen, "Open another file")
                    .disabled(!can_open)
                    .on_click(cx.listener(|this, _, window, cx| this.choose_file(window, cx))),
            )
            .child(
                icon_button("hex-save-as", IconName::Download, "Save as another file")
                    .disabled(is_busy)
                    .tooltip_with_action("Save as…", &SaveAs, window)
                    .on_click(dispatch(SaveAs)),
            )
            .child(
                Button::new("hex-save")
                    .primary()
                    .small()
                    .label("Save")
                    .disabled(!is_changed || is_busy)
                    .tooltip_with_action("Save the changes", &Save, window)
                    .on_click(dispatch(Save)),
            )
            .into_any_element()
    }

    fn render_find(&self, cx: &mut Context<Self>) -> AnyElement {
        let window = Some(WINDOW_CONTEXT);
        h_flex()
            .min_w_0()
            .flex_1()
            .flex_wrap()
            .gap_1()
            .child(
                InputBox::new(&self.search.needle)
                    .id("hex-needle")
                    .aria_label("Find in the file")
                    .small()
                    .flex_1()
                    .min_w(px(120.))
                    .prefix(quiet_icon(IconName::Search, cx)),
            )
            .child(segments(
                "needle-format",
                "Format of the search",
                &[
                    ("find-text", "Text", Side::Text),
                    ("find-hex", "Hex", Side::Hex),
                ],
                self.search.side,
                cx.listener(|this, side: &Side, _, cx| this.set_needle_side(*side, cx)),
                cx,
            ))
            .child(
                icon_button(
                    "find-case",
                    IconName::CaseSensitive,
                    "Ignore upper and lower case",
                )
                .toggled(self.search.ignores_case)
                .selected(self.search.ignores_case)
                .disabled(self.search.side == Side::Hex)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.set_ignores_case(!this.search.ignores_case, cx);
                })),
            )
            .child(
                icon_button(
                    "find-previous",
                    IconName::ArrowUp,
                    "Find the previous place",
                )
                .tooltip_with_action("Previous place", &FindPrevious, window)
                .on_click(dispatch(FindPrevious)),
            )
            .child(
                icon_button("find-next", IconName::ArrowDown, "Find the next place")
                    .tooltip_with_action("Next place", &FindNext, window)
                    .on_click(dispatch(FindNext)),
            )
            .into_any_element()
    }

    fn render_go_to(&self, cx: &mut Context<Self>) -> AnyElement {
        h_flex()
            .min_w_0()
            .flex_1()
            .gap_1()
            .child(
                InputBox::new(&self.search.position)
                    .id("hex-position")
                    .aria_label("Position in the file")
                    .small()
                    .flex_1()
                    .min_w(px(120.))
                    .prefix(quiet_icon(IconName::MapPin, cx)),
            )
            .child(
                Button::new("hex-go")
                    .outline()
                    .small()
                    .label("Go")
                    .accessibility_label("Go to the position")
                    .on_click(cx.listener(|this, _, window, cx| this.go_to(window, cx))),
            )
            .into_any_element()
    }

    fn render_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let content = match self.search.bar? {
            Bar::Find => self.render_find(cx),
            Bar::GoTo => self.render_go_to(cx),
        };
        let problem = self.search.problem.clone().map(|problem| {
            div()
                .id("hex-bar-problem")
                .test_support()
                .role(Role::Alert)
                .aria_label(problem.clone())
                .text_size(CAPTION)
                .text_color(tone_color(Tone::Bad, cx))
                .child(problem)
        });
        let bar = v_flex()
            .id("hex-bar")
            .test_support()
            .flex_none()
            .gap_1()
            .pl_4()
            .pr_2()
            .py_1p5()
            .border_b_1()
            .border_color(cx.theme().border)
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                cx.stop_propagation();
                this.close_bar(window, cx);
            }))
            .child(
                h_flex().items_start().gap_1().child(content).child(
                    icon_button("hex-close-bar", IconName::X, "Close")
                        .on_click(cx.listener(|this, _, window, cx| this.close_bar(window, cx))),
                ),
            )
            .children(problem);
        Some(bar.into_any_element())
    }

    /// Shows why the file and the view differ, and the possible next steps.
    fn render_trouble(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let trouble = self.trouble.as_ref()?;
        let problem = &trouble.problem;
        let is_changed = self.is_changed();
        let reopen = if is_changed {
            "Discard the changes"
        } else {
            "Open again"
        };
        // A save fails only for changed bytes.
        let can_reopen = is_changed || trouble.is_outdated;
        let text = format!("{} {}", problem.message, problem.hint);
        let bar = h_flex()
            .id("hex-trouble")
            .test_support()
            .role(Role::Alert)
            .aria_label(text.trim().to_owned())
            .flex_none()
            .flex_wrap()
            .gap_2()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(tone_color(Tone::Bad, cx).opacity(0.08))
            .text_size(BODY)
            .child(
                Icon::new(IconName::TriangleAlert)
                    .small()
                    .flex_none()
                    .text_color(tone_color(Tone::Bad, cx)),
            )
            .child(div().flex_1().min_w(px(200.)).child(text.trim().to_owned()))
            .children((is_changed && trouble.can_save_as).then(|| {
                Button::new("trouble-save-as")
                    .outline()
                    .small()
                    .label("Save as…")
                    .on_click(dispatch(SaveAs))
            }))
            .children(can_reopen.then(|| {
                Button::new("trouble-reopen")
                    .outline()
                    .small()
                    .label(reopen)
                    .on_click(cx.listener(|this, _, window, cx| this.reopen(window, cx)))
            }))
            .child(
                icon_button("trouble-close", IconName::X, "Hide the message")
                    .on_click(cx.listener(|this, _, window, cx| this.dismiss_trouble(window, cx))),
            );
        Some(bar.into_any_element())
    }

    /// Shows the last message, or the progress of a slow job, and how the keys work.
    fn render_status(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let progress = self.progress();
        let (text, color) = match (&progress, &self.message) {
            (Some((text, _)), _) => (text.clone(), theme.foreground),
            (None, Some(message)) if message.is_problem => {
                (message.text.clone(), tone_color(Tone::Bad, cx))
            }
            (None, Some(message)) => (message.text.clone(), theme.foreground),
            (None, None) => {
                let start = self.selected().start;
                let count = self.selected_count();
                (
                    format!("0x{start:x}, {count} selected"),
                    theme.muted_foreground,
                )
            }
        };
        let is_problem = progress.is_none() && self.message.as_ref().is_some_and(|m| m.is_problem);
        let share = progress.as_ref().and_then(|(_, share)| *share);
        h_flex()
            .flex_none()
            .min_h_9()
            .gap_2()
            .px_4()
            .py_1()
            .border_t_1()
            .border_color(theme.border)
            .text_size(CAPTION)
            .children(progress.as_ref().map(|_| Spinner::new().small()))
            .children(is_problem.then(|| {
                let icon = Icon::new(IconName::CircleX).small().flex_none();
                icon.text_color(tone_color(Tone::Bad, cx))
            }))
            .child(
                div()
                    .id("hex-status")
                    .test_support()
                    .role(Role::Status)
                    .aria_label(text.clone())
                    .flex_1()
                    .min_w_0()
                    .text_color(color)
                    .child(text),
            )
            .children(share.map(|share| {
                Progress::new("hex-share")
                    .w(px(96.))
                    .value(share)
                    .color(cx.theme().muted_foreground)
                    .accessibility_label("Progress")
            }))
            .children(progress.is_some().then(|| {
                Button::new("hex-stop")
                    .outline()
                    .xsmall()
                    .label("Stop")
                    .tooltip_with_action("Stop", &StopTool, Some(WINDOW_CONTEXT))
                    .on_click(dispatch(StopTool))
            }))
            .child(segments(
                "typing",
                "New bytes",
                &[
                    ("typing-overwrite", "Overwrite", false),
                    ("typing-insert", "Insert", true),
                ],
                self.typing.inserts,
                cx.listener(|this, inserts: &bool, _, cx| this.set_inserting(*inserts, cx)),
                cx,
            ))
            .into_any_element()
    }

    fn render_unreadable(&self, cx: &App) -> Option<AnyElement> {
        let problem = self.visible.problem.as_ref()?;
        let text = format!("{} {}", problem.message, problem.hint);
        let line = div()
            .id("hex-unreadable")
            .test_support()
            .role(Role::Alert)
            .aria_label(text.clone())
            .absolute()
            .inset_0()
            .p_4()
            .text_size(BODY)
            .text_color(tone_color(Tone::Bad, cx))
            .child(text);
        Some(line.into_any_element())
    }
}

impl Render for HexView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(report) = self.values_report.take() {
            self.values
                .update(cx, |values, cx| values.show(report, window, cx));
        }
        if std::mem::take(&mut self.wants_focus) && !window.has_active_dialog(cx) {
            self.focus(window, cx);
        }
        let this = cx.weak_entity();
        let border = cx.theme().border;
        let panel_width = self.panel_width();
        let grid = self.render_grid(window, cx);
        let grid = div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(grid)
            .children(self.render_unreadable(cx));
        let panel = div()
            .id("hex-values")
            .test_support()
            .flex_none()
            .border_color(border)
            .map(|this| {
                if let Some(width) = panel_width {
                    this.h_full().w(width).border_l_1()
                } else {
                    this.w_full().h(relative(PANEL_SHARE)).border_t_1()
                }
            })
            .child(self.render_values(cx));
        let content = if panel_width.is_some() {
            h_flex().items_stretch()
        } else {
            v_flex()
        };
        v_flex()
            .id("hex-editor")
            .test_support()
            .key_context(HEX_CONTEXT)
            .size_full()
            .min_w_0()
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                cx.stop_propagation();
                this.request(paths.paths().first().cloned(), window, cx);
            }))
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
            .child(self.render_header(cx))
            .children(self.render_bar(cx))
            .children(self.render_trouble(cx))
            .child(content.flex_1().min_h_0().w_full().child(grid).child(panel))
            .child(self.render_status(cx))
    }
}
