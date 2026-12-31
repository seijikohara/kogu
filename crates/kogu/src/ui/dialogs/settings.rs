//! The settings.

use gpui_kit::{
    App, AppContext as _, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window,
    component::{
        ActiveTheme as _, Disableable as _, Icon, Sizable as _, WindowExt as _,
        button::Button,
        dialog::DialogEntrance,
        h_flex,
        radio::{Radio, RadioGroup},
        setting::{
            SettingField, SettingGroup, SettingItem, SettingPage, Settings as Pages, SettingsState,
        },
    },
    div, px,
};
use kogu_ui::{assets::IconName, elements::icon_button, theme::BODY};

use super::dialog_width;
use crate::{
    actions::{LargerText, SmallerText, WINDOW_CONTEXT},
    settings::{Appearance, Settings, TEXT_SIZES},
};

const WIDTH: f32 = 760.;
const HEIGHT: f32 = 400.;
/// The height of the title, the margins of the dialog, and the margins of the window.
const HEIGHT_AROUND_PAGES: f32 = 112.;
/// The width of the list with the pages.
const PAGE_LIST_WIDTH: f32 = 180.;
const APPEARANCES: [(Appearance, &str); 3] = [
    (Appearance::System, "Match macOS"),
    (Appearance::Light, "Light"),
    (Appearance::Dark, "Dark"),
];

struct SettingsView {
    pages: Entity<SettingsState>,
}

/// Shows the settings. A change applies at once.
pub fn open(window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        return;
    }
    let view = cx.new(|cx| {
        cx.observe_global::<Settings>(|_, cx| cx.notify()).detach();
        SettingsView {
            pages: cx.new(|cx| SettingsState::new(window, cx)),
        }
    });
    let pages = view.read(cx).pages.clone();
    window.open_dialog(cx, move |dialog, window, _| {
        dialog
            .title("Settings")
            .w(dialog_width(WIDTH, window))
            .entrance(DialogEntrance::FadeSlide)
            // The Return key in the search field must not close the dialog.
            .on_ok(|_, _, _| false)
            .child(view.clone())
    });
    // The dialog takes the focus when it appears for the first time.
    window.defer(cx, move |window, cx| {
        pages.focus_handle(cx).focus(window, cx);
    });
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let space = window.viewport_size().height - px(HEIGHT_AROUND_PAGES);
        let theme = cx.theme();
        div()
            .h(px(HEIGHT).min(space))
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(
                Pages::new("settings")
                    .state(&self.pages)
                    .sidebar_width(px(PAGE_LIST_WIDTH))
                    .page(appearance_page())
                    .page(tools_page()),
            )
    }
}

fn appearance_page() -> SettingPage {
    page("Appearance", IconName::SunMoon).group(
        SettingGroup::new()
            .item(
                SettingItem::new("Colors", SettingField::render(|_, _, cx| colors(cx)))
                    .description("The colors of the window.")
                    .keywords(["appearance", "theme", "light", "dark"]),
            )
            .item(
                SettingItem::new("Text size", SettingField::render(|_, _, cx| text_size(cx)))
                    .description("The size of all texts, in points.")
                    .keywords(["font", "zoom"]),
            ),
    )
}

fn tools_page() -> SettingPage {
    let wrap = SettingField::switch(
        |cx| Settings::get(cx).wraps_lines,
        |is_on, cx| Settings::update(cx, |values| values.wraps_lines = is_on),
    );
    let clear = SettingField::render(|_, _, cx| {
        let clear = Button::new("clear-recent")
            .outline()
            .small()
            .label("Clear")
            .accessibility_label("Clear the recent tools")
            .disabled(Settings::get(cx).recent.is_empty())
            .on_click(|_, _, cx| Settings::update(cx, |values| values.recent.clear()));
        // A narrow page would stretch the button.
        h_flex().child(clear)
    });
    page("Tools", IconName::List).group(
        SettingGroup::new()
            .item(
                SettingItem::new("Wrap long lines", wrap)
                    .id("wrap-lines")
                    .description("A long line continues in the next row."),
            )
            .item(
                SettingItem::new("Recent tools", clear)
                    .description("The start page shows the last tools."),
            ),
    )
}

/// Returns a page without the button that resets its settings.
fn page(title: &'static str, icon: IconName) -> SettingPage {
    SettingPage::new(title)
        .icon(Icon::new(icon))
        .resettable(false)
}

fn colors(cx: &App) -> impl IntoElement + use<> {
    let appearance = Settings::get(cx).appearance;
    let selected = APPEARANCES
        .iter()
        .position(|(other, _)| *other == appearance);
    RadioGroup::horizontal("appearance")
        .gap_3()
        .selected_index(selected)
        .children(APPEARANCES.map(|(_, label)| Radio::new(label).label(label).small()))
        .on_change(|position: &usize, _, cx| {
            if let Some((appearance, _)) = APPEARANCES.get(*position) {
                Settings::update(cx, |values| values.appearance = *appearance);
            }
        })
}

/// Returns the buttons that change the text size by one step.
fn text_size(cx: &App) -> impl IntoElement + use<> {
    let size = Settings::get(cx).text_size;
    let button = |id, icon, label, is_larger, limit: Option<&u8>| {
        icon_button(id, icon, label)
            .disabled(limit == Some(&size))
            .on_click(move |_, _, cx| {
                Settings::update(cx, |values| values.change_text_size(is_larger));
            })
    };
    h_flex()
        .gap_1()
        .child(
            button(
                "smaller-text",
                IconName::Minus,
                "Smaller text",
                false,
                TEXT_SIZES.first(),
            )
            .tooltip_with_action("Smaller text", &SmallerText, Some(WINDOW_CONTEXT)),
        )
        .child(
            div()
                .id("text-size")
                .role(Role::Label)
                .aria_label(SharedString::from(format!("Text size {size}")))
                .w_10()
                .text_center()
                .text_size(BODY)
                .child(size.to_string()),
        )
        .child(
            button(
                "larger-text",
                IconName::Plus,
                "Larger text",
                true,
                TEXT_SIZES.last(),
            )
            .tooltip_with_action("Larger text", &LargerText, Some(WINDOW_CONTEXT)),
        )
}
