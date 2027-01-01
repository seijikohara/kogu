//! The list that finds a tool, runs a command, or opens a value in a tool.

use std::{iter, sync::Arc};

use gpui_kit::{
    Action, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, WeakEntity, Window,
    component::{
        ActiveTheme as _, IndexPath, Sizable as _, WindowExt as _,
        command::{Command as CommandList, CommandGroup, CommandItem, CommandState},
        dialog::DialogEntrance,
        h_flex,
        kbd::Kbd,
        v_flex,
    },
    div, px, rems,
};
use kogu_tool::{Clipping, Confidence, Input, Tone, Tool};
use kogu_ui::{
    assets::IconName,
    elements::{button_caption, caption, quiet_icon, strip},
    theme::BODY,
};

use super::{
    Shell,
    commands::{COMMANDS, Command},
    dialogs::dialog_width,
};
use crate::{
    actions::{WINDOW_CONTEXT, key_text},
    catalog::{Catalog, Found, Recognizer, Terms, icon_of, search},
};

const WIDTH: f32 = 600.;
/// Shows about 11 rows.
const LIST_HEIGHT: f32 = 27.;
/// A tool shows each text that it receives, also a hidden one.
const SECRET_NOTE: &str = "The next tool shows the secret text.";

/// The content of the list.
#[derive(Clone, Debug)]
pub enum Purpose {
    /// Opens a tool, or runs a command.
    Find,
    /// Opens a tool with a value. The list contains only the tools that accept it.
    Use(Clipping),
}

/// What a row does.
#[derive(Clone)]
enum Act {
    Open(&'static str),
    /// Opens a tool with a value.
    Use(&'static str, Input),
    Run(fn() -> Box<dyn Action>),
}

struct Row {
    icon: IconName,
    name: &'static str,
    detail: SharedString,
    /// The purpose of the row for VoiceOver.
    label: SharedString,
    act: Act,
}

struct Group {
    title: &'static str,
    rows: Vec<Row>,
}

struct Palette {
    shell: WeakEntity<Shell>,
    catalog: Catalog,
    purpose: Purpose,
    /// The commands that have an effect.
    commands: Vec<&'static Command>,
    /// The tools that accept the value without a recognition.
    others: Vec<(Arc<dyn Tool>, Input)>,
    recognizer: Entity<Recognizer>,
    state: Entity<CommandState>,
    query: String,
    groups: Vec<Group>,
}

/// Opens the list above the window.
pub fn open(purpose: Purpose, shell: &Shell, window: &mut Window, cx: &mut Context<Shell>) {
    let page = shell.page().map(|page| page.read(cx));
    let commands = COMMANDS.iter().filter(|command| {
        // The list is already open.
        let action = (command.action)();
        !action.partial_eq(&crate::actions::FindTool) && command.is_possible(page, cx)
    });
    let commands = commands.collect();
    let (catalog, shell) = (shell.catalog().clone(), cx.weak_entity());
    let palette = cx.new(|cx| {
        let recognizer = cx.new(|_| Recognizer::new(catalog.clone()));
        let mut others = Vec::new();
        if let Purpose::Use(clipping) = &purpose {
            recognizer.update(cx, |this, cx| this.ask(clipping.clone(), cx));
            if let Clipping::Text { text, .. } = clipping {
                let tools = catalog.tools().iter();
                others = tools
                    .filter_map(|tool| Some((tool.clone(), tool.receive(text)?)))
                    .collect();
            }
        }
        cx.observe(&recognizer, |this: &mut Palette, _, cx| this.list(cx))
            .detach();
        let mut palette = Palette {
            shell,
            catalog,
            purpose,
            commands,
            others,
            recognizer,
            state: cx.new(|cx| CommandState::new(window, cx)),
            query: String::new(),
            groups: Vec::new(),
        };
        palette.list(cx);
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
    /// Collects the rows for the text of the search.
    fn list(&mut self, cx: &mut Context<Self>) {
        let recognizer = self.recognizer.read(cx);
        // The rows for an earlier text would open a wrong value.
        let found = if recognizer.is_asking() {
            &[]
        } else {
            recognizer.found()
        };
        self.groups = match &self.purpose {
            Purpose::Find => self.find(found),
            // The tools that know the value have the first places, so the list waits.
            Purpose::Use(_) if recognizer.is_asking() => Vec::new(),
            Purpose::Use(_) => self.accept(found),
        };
        self.groups.retain(|group| !group.rows.is_empty());
        cx.notify();
    }

    /// Returns the tools and the commands that match the search, and the tools that know
    /// the text of the search.
    fn find(&self, found: &[Found]) -> Vec<Group> {
        let tools = self.catalog.search(&self.query);
        let commands = search(&self.query, &self.commands, |command| Terms {
            name: command.label,
            summary: "",
            keywords: command.keywords,
        });
        let best = |rank: Option<u32>| rank.unwrap_or(u32::MAX);
        let is_command =
            best(commands.first().map(|row| row.0)) < best(tools.first().map(|row| row.0));
        let is_unknown = tools.is_empty() && commands.is_empty();
        // Every short text is possible for some tools. A search must not show them.
        let is_value =
            |found: &&Found| is_unknown || found.recognition.confidence > Confidence::Possible;
        let values = Group {
            title: "Open as",
            rows: found.iter().filter(is_value).map(Row::of_value).collect(),
        };
        let tools = Group {
            title: "Tools",
            rows: tools.iter().map(|(_, tool)| Row::of_tool(tool)).collect(),
        };
        let commands = Group {
            title: "Commands",
            rows: commands
                .iter()
                .map(|(_, command)| Row::of_command(command))
                .collect(),
        };
        if is_command {
            vec![values, commands, tools]
        } else {
            vec![values, tools, commands]
        }
    }

    /// Returns the tools that accept the value.
    fn accept(&self, found: &[Found]) -> Vec<Group> {
        let matches = self.catalog.search(&self.query);
        let is_match = |id| matches.iter().any(|(_, tool)| tool.info().id == id);
        let known = found.iter().filter(|found| is_match(found.tool.info().id));
        let is_known = |id| found.iter().any(|found| found.tool.info().id == id);
        let others = matches.iter().filter_map(|(_, tool)| {
            let id = tool.info().id;
            let (_, input) = self
                .others
                .iter()
                .find(|(other, _)| other.info().id == id)?;
            let act = Act::Use(id, input.clone());
            (!is_known(id)).then(|| Row {
                act,
                ..Row::of_tool(tool)
            })
        });
        vec![
            Group {
                title: "Tools for the value",
                rows: known
                    .map(|found| Row {
                        label: found.tool.info().name.into(),
                        ..Row::of_value(found)
                    })
                    .collect(),
            },
            Group {
                title: "Other tools",
                rows: others.collect(),
            },
        ]
    }

    fn change_query(&mut self, query: String, cx: &mut Context<Self>) {
        self.query = query;
        if matches!(self.purpose, Purpose::Find) {
            let clipping = Clipping::text(self.query.as_str());
            self.recognizer
                .update(cx, |this, cx| this.ask(clipping, cx));
        }
        self.list(cx);
    }

    fn confirm(&mut self, path: IndexPath, window: &mut Window, cx: &mut Context<Self>) {
        let row = self
            .groups
            .get(path.section)
            .and_then(|group| group.rows.get(path.row));
        let Some(act) = row.map(|row| row.act.clone()) else {
            return;
        };
        let shell = self.shell.clone();
        let is_part = matches!(self.purpose, Purpose::Use(_));
        window.close_dialog(cx);
        // The page needs the focus after the end of the dialog.
        window.defer(cx, move |window, cx| {
            // The window can be closed.
            let _ = shell.update(cx, |shell, cx| match act {
                Act::Open(id) => shell.open_tool(id, None, window, cx),
                Act::Use(id, input) if is_part => shell.connect_tool(id, input, window, cx),
                Act::Use(id, input) => shell.open_tool(id, Some(input), window, cx),
                Act::Run(action) => window.dispatch_action(action(), cx),
            });
        });
    }
}

impl Row {
    fn of_tool(tool: &Arc<dyn Tool>) -> Self {
        let info = tool.info();
        Self {
            icon: icon_of(info),
            name: info.name,
            detail: info.summary.into(),
            label: info.name.into(),
            act: Act::Open(info.id),
        }
    }

    fn of_value(found: &Found) -> Self {
        let recognition = &found.recognition;
        let info = found.tool.info();
        Self {
            detail: recognition.description.clone().into(),
            label: format!("Open as {} in {}", recognition.description, info.name).into(),
            act: Act::Use(info.id, recognition.input.clone()),
            ..Self::of_tool(&found.tool)
        }
    }

    fn of_command(command: &Command) -> Self {
        Self {
            icon: command.icon,
            name: command.label,
            detail: SharedString::default(),
            label: command.label.into(),
            act: Act::Run(command.action),
        }
    }

    /// Draws the row. The first row of a group receives the title of the group.
    ///
    /// VoiceOver reads only the label of a row, and the title of a group has no node. So the
    /// label contains all texts, and the first row also names the group.
    fn render(&self, group: Option<&'static str>, window: &Window) -> CommandItem {
        let (icon, name, detail) = (self.icon, self.name, self.detail.clone());
        let keys = match &self.act {
            Act::Run(action) => key_text(action().as_ref(), WINDOW_CONTEXT, window),
            _ => None,
        };
        let label = self.label.as_str();
        let group = group.filter(|title| !label.starts_with(title));
        let more = [detail.as_str(), keys.as_deref().unwrap_or_default()]
            .into_iter()
            .filter(|text| !text.is_empty() && !label.contains(text));
        let texts: Vec<_> = iter::once(label).chain(more).chain(group).collect();
        CommandItem::new()
            .label(texts.join(", "))
            .child(move |_, cx| {
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2p5()
                    .text_size(BODY)
                    .child(quiet_icon(icon, cx))
                    .child(div().flex_none().child(name))
                    .child(
                        button_caption(detail.clone(), cx)
                            .flex_1()
                            .min_w_0()
                            .truncate(),
                    )
                    .children(keys.clone().map(Kbd::label))
            })
    }
}

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.weak_entity();
        let groups: Vec<CommandGroup> = self
            .groups
            .iter()
            .map(|group| {
                let rows = group.rows.iter().enumerate().map(|(position, row)| {
                    row.render((position == 0).then_some(group.title), window)
                });
                CommandGroup::new().label(group.title).items(rows)
            })
            .collect();
        let is_find = matches!(self.purpose, Purpose::Find);
        let placeholder = if is_find {
            "Find a tool or a command, or type a value"
        } else {
            "Use the value in a tool"
        };
        let is_secret = matches!(
            self.purpose,
            Purpose::Use(Clipping::Text {
                is_secret: true,
                ..
            })
        );
        // VoiceOver starts at the field of the search, which is below the note.
        let label = if is_secret {
            format!("{placeholder}. {SECRET_NOTE}")
        } else {
            placeholder.to_owned()
        };
        let empty = if !is_find && self.recognizer.read(cx).is_asking() {
            "Looking for the tools…"
        } else if !is_find && self.query.is_empty() {
            "No tool accepts the value"
        } else {
            "Nothing matches the search"
        };
        let mut list = CommandList::new(&self.state);
        for group in groups {
            list = list.group(group);
        }
        let list = list
            .large()
            .bordered(false)
            .rounded(cx.theme().radius_lg)
            // The dark surface of a dialog hides the background of the selected row.
            .bg(cx.theme().background)
            .max_h(rems(LIST_HEIGHT))
            .filterable(false)
            .placeholder(placeholder)
            .aria_label(label)
            .empty(move |_, _, cx| caption(empty, cx).py(px(24.)))
            .on_query({
                let this = this.clone();
                move |query, _, cx| {
                    let query = query.to_owned();
                    // The list can be closed.
                    let _ = this.update(cx, |this, cx| this.change_query(query, cx));
                }
            })
            .on_confirm(move |path, window, cx| {
                let _ = this.update(cx, |this, cx| this.confirm(path, window, cx));
            });
        v_flex()
            .rounded(cx.theme().radius_lg)
            .bg(cx.theme().background)
            .children(is_secret.then(|| strip("secret-note", Tone::Caution, SECRET_NOTE)))
            .child(list)
    }
}
