//! The title bar with the tool, its modes, and its commands.

use gpui_kit::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, Role, StatefulInteractiveElement as _, Styled as _, Window,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, StyledExt as _, TitleBar,
        button::{Button, ButtonVariants as _},
        h_flex,
        tab::{Tab, TabBar},
    },
    div, px,
};
use kogu_tool::Trigger;
use kogu_ui::{
    assets::IconName,
    elements::icon_button,
    theme::{BODY, TITLE_BAR_HEIGHT},
};

use super::{Page, Shell};
use crate::{
    actions::{
        ClearForm, LoadExample, RunTool, ShowStart, StopTool, ToggleFavorite, ToggleSidebar,
        WINDOW_CONTEXT, dispatch,
    },
    catalog::icon_of,
    settings::Settings,
};

/// The width of the window that shows the names of all commands.
const LABEL_WIDTH: Pixels = px(860.);

impl Shell {
    pub(super) fn render_title_bar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let page = self.page().cloned();
        let theme = cx.theme();
        // A larger text needs more space.
        let scale = theme.font_size / px(16.);
        let has_labels = window.viewport_size().width >= LABEL_WIDTH * scale;
        let start = icon_button("start-page", IconName::House, "New value")
            .disabled(page.is_none())
            .tooltip_with_action("New value", &ShowStart, Some(WINDOW_CONTEXT))
            .on_click(dispatch(ShowStart));
        TitleBar::new()
            .h(TITLE_BAR_HEIGHT)
            .bg(theme.sidebar)
            .border_color(theme.border)
            .child(
                h_flex()
                    .id("title-bar")
                    .size_full()
                    .min_w_0()
                    .gap_1()
                    .pr_3()
                    .child(sidebar_button(cx))
                    .child(start)
                    .children(page.map(|page| render_tool(&page, has_labels, cx))),
            )
    }
}

fn sidebar_button(cx: &App) -> impl IntoElement + use<> {
    let is_hidden = Settings::get(cx).hides_sidebar;
    let label = if is_hidden {
        "Show the sidebar"
    } else {
        "Hide the sidebar"
    };
    icon_button("sidebar", IconName::PanelLeft, label)
        .tooltip_with_action(label, &ToggleSidebar, Some(WINDOW_CONTEXT))
        .on_click(dispatch(ToggleSidebar))
}

fn render_tool(entity: &Entity<Page>, has_labels: bool, cx: &App) -> AnyElement {
    let page = entity.read(cx);
    let info = page.tool().info();
    let is_active = page.is_active(cx);
    let is_favorite = Settings::get(cx).is_favorite(info.id);
    let (star, favorite) = if is_favorite {
        (IconName::StarOff, "Remove from the favorites")
    } else {
        (IconName::Star, "Add to the favorites")
    };
    let clear = if has_labels {
        Button::new("clear").ghost().small().label("Clear")
    } else {
        icon_button("clear", IconName::X, "Clear")
    };
    h_flex()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(
            h_flex()
                .id("tool-name")
                .role(Role::Heading)
                .aria_label(info.name)
                .min_w_0()
                .gap_2()
                .px_2()
                .child(Icon::new(icon_of(info)).small().flex_none())
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(BODY)
                        .font_semibold()
                        .child(info.name),
                ),
        )
        .children(render_modes(entity, cx))
        .child(div().flex_1())
        .children(run_button(page, cx))
        .child(
            icon_button("example", IconName::Sparkles, "Load an example")
                .disabled(!page.has_example() || is_active)
                .tooltip_with_action("Load an example", &LoadExample, Some(WINDOW_CONTEXT))
                .on_click(dispatch(LoadExample)),
        )
        .child(
            icon_button("favorite", star, favorite)
                .tooltip_with_action(favorite, &ToggleFavorite, Some(WINDOW_CONTEXT))
                .on_click(dispatch(ToggleFavorite)),
        )
        .child(
            clear
                .disabled(is_active)
                .tooltip_with_action("Remove all values", &ClearForm, Some(WINDOW_CONTEXT))
                .on_click(dispatch(ClearForm)),
        )
        .into_any_element()
}

fn render_modes(entity: &Entity<Page>, cx: &App) -> Option<AnyElement> {
    let page = entity.read(cx);
    let modes = page.tool().modes();
    let selected = modes.iter().position(|mode| mode.id == page.mode())?;
    let page = entity.clone();
    let tabs = TabBar::new("modes")
        .segmented()
        .small()
        .selected_index(selected)
        .children(modes.iter().map(|mode| Tab::new().label(mode.label)))
        .on_click(move |position, window, cx| {
            let mode = modes[*position].id;
            page.update(cx, |page, cx| page.set_mode(mode, window, cx));
        });
    Some(div().min_w_0().child(tabs).into_any_element())
}

/// Shows the button that runs the tool, or the button that stops it.
fn run_button(page: &Page, cx: &App) -> Option<Button> {
    if page.is_slow(cx) {
        let stop = Button::new("stop")
            .outline()
            .small()
            .icon(IconName::CircleStop)
            .label("Stop")
            .tooltip_with_action("Stop the tool", &StopTool, Some(WINDOW_CONTEXT))
            .on_click(dispatch(StopTool));
        return Some(stop);
    }
    let (Trigger::Again { label } | Trigger::Request { label }) = page.trigger() else {
        return None;
    };
    let run = Button::new("run")
        .primary()
        .small()
        .icon(IconName::Play)
        .label(label)
        .tooltip_with_action(label, &RunTool, Some(WINDOW_CONTEXT))
        .on_click(dispatch(RunTool));
    Some(run)
}
