//! The list that finds a tool.

use std::sync::Arc;

use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, WeakEntity, Window,
    component::{
        ActiveTheme as _, Sizable as _, WindowExt as _,
        command::{Command, CommandGroup, CommandItem, CommandState},
        dialog::DialogEntrance,
        h_flex,
    },
    div, px, rems,
};
use kogu_tool::{Clipping, Input, Tool};
use kogu_ui::{
    elements::{caption, quiet_icon},
    theme::BODY,
};

use super::{Shell, dialogs::dialog_width};
use crate::catalog::{Catalog, Recognizer, icon_of};

const WIDTH: f32 = 600.;
/// Shows about 11 rows.
const LIST_HEIGHT: f32 = 27.;

/// The tools of the list.
#[derive(Clone, Debug)]
pub enum Purpose {
    /// Opens a tool.
    Find,
    /// Opens a tool with a value. The list contains only the tools that accept it.
    Use(Clipping),
}

struct Row {
    tool: Arc<dyn Tool>,
    detail: SharedString,
    /// The input for a value.
    input: Option<Input>,
}

struct Palette {
    shell: WeakEntity<Shell>,
    catalog: Catalog,
    purpose: Purpose,
    recognizer: Entity<Recognizer>,
    state: Entity<CommandState>,
    query: String,
    rows: Vec<Row>,
}

/// Opens the list above the window.
pub fn open(purpose: Purpose, catalog: Catalog, window: &mut Window, cx: &mut Context<Shell>) {
    let shell = cx.weak_entity();
    let palette = cx.new(|cx| {
        let recognizer = cx.new(|_| Recognizer::new(catalog.clone()));
        if let Purpose::Use(clipping) = &purpose {
            recognizer.update(cx, |this, cx| this.ask(clipping.clone(), cx));
        }
        cx.observe(&recognizer, |this: &mut Palette, _, cx| this.search(cx))
            .detach();
        let mut palette = Palette {
            shell,
            catalog,
            purpose,
            recognizer,
            state: cx.new(|cx| CommandState::new(window, cx)),
            query: String::new(),
            rows: Vec::new(),
        };
        palette.search(cx);
        palette
    });
    window.open_dialog(cx, {
        let palette = palette.clone();
        move |dialog, window, _| {
            let palette = palette.clone();
            dialog
                .close_button(false)
                .entrance(DialogEntrance::Fade)
                .w(dialog_width(WIDTH, window))
                .p_0()
                .content(move |content, _, _| content.child(palette.clone()))
        }
    });
    let state = palette.read(cx).state.clone();
    // The dialog takes the focus when it appears for the first time.
    window.defer(cx, move |window, cx| {
        state.update(cx, |state, cx| state.focus(window, cx));
    });
}

impl Palette {
    fn search(&mut self, cx: &mut Context<Self>) {
        let tools = self.catalog.search(&self.query);
        self.rows = match &self.purpose {
            Purpose::Find => tools.into_iter().map(Row::new).collect(),
            Purpose::Use(clipping) => {
                let found = self.recognizer.read(cx).found();
                let is_match = |id| tools.iter().any(|tool| tool.info().id == id);
                let known = found
                    .iter()
                    .filter(|found| is_match(found.tool.info().id))
                    .map(|found| Row {
                        tool: found.tool.clone(),
                        detail: found.recognition.description.clone().into(),
                        input: Some(found.recognition.input.clone()),
                    });
                let is_unknown = |tool: &&Arc<dyn Tool>| {
                    let id = tool.info().id;
                    found.iter().all(|found| found.tool.info().id != id)
                };
                let others = tools.iter().filter(is_unknown).filter_map(|tool| {
                    let Clipping::Text { text, .. } = clipping else {
                        return None;
                    };
                    let input = tool.receive(text)?;
                    Some(Row {
                        input: Some(input),
                        ..Row::new(tool.clone())
                    })
                });
                known.chain(others).collect()
            }
        };
        cx.notify();
    }

    fn confirm(&mut self, position: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.rows.get(position) else {
            return;
        };
        let (id, input, shell) = (row.tool.info().id, row.input.clone(), self.shell.clone());
        window.close_dialog(cx);
        // The page needs the focus after the end of the dialog.
        window.defer(cx, move |window, cx| {
            // The window can be closed.
            let _ = shell.update(cx, |shell, cx| match input {
                Some(input) => shell.connect_tool(id, input, window, cx),
                None => shell.open_tool(id, None, window, cx),
            });
        });
    }
}

impl Row {
    fn new(tool: Arc<dyn Tool>) -> Self {
        Self {
            detail: tool.info().summary.into(),
            tool,
            input: None,
        }
    }
}

impl Render for Palette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.weak_entity();
        let items = self.rows.iter().map(|row| {
            let (info, detail) = (row.tool.info(), row.detail.clone());
            CommandItem::new().label(info.name).child(move |_, cx| {
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2p5()
                    .text_size(BODY)
                    .child(quiet_icon(icon_of(info), cx))
                    .child(div().flex_none().child(info.name))
                    .child(caption(detail.clone(), cx).flex_1().min_w_0().truncate())
            })
        });
        let placeholder = match &self.purpose {
            Purpose::Find => "Find a tool",
            Purpose::Use(_) => "Use the value in a tool",
        };
        Command::new(&self.state)
            .group(CommandGroup::new().items(items))
            .large()
            .bordered(false)
            .rounded(cx.theme().radius_lg)
            .max_h(rems(LIST_HEIGHT))
            .filterable(false)
            .placeholder(placeholder)
            .aria_label(placeholder)
            .empty(|_, _, cx| caption("No tool matches the search", cx).py(px(24.)))
            .on_query({
                let this = this.clone();
                move |query, _, cx| {
                    let query = query.to_owned();
                    // The list can be closed.
                    let _ = this.update(cx, |this, cx| {
                        this.query = query;
                        this.search(cx);
                    });
                }
            })
            .on_confirm(move |path, window, cx| {
                let _ = this.update(cx, |this, cx| this.confirm(path.row, window, cx));
            })
    }
}
