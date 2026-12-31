//! The settings.

use gpui_kit::{
    App, AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    component::{
        Disableable as _, Sizable as _, StyledExt as _, WindowExt as _,
        button::Button,
        dialog::DialogEntrance,
        h_flex,
        switch::Switch,
        tab::{Tab, TabBar},
        v_flex,
    },
    div, rems,
};
use kogu_ui::{
    assets::IconName,
    elements::{caption, icon_button},
    theme::BODY,
};

use super::dialog_width;
use crate::{
    actions::{LargerText, SmallerText, WINDOW_CONTEXT},
    settings::{Appearance, Settings, TEXT_SIZES, Values},
};

const WIDTH: f32 = 560.;
/// The lowest width of a name. In a narrow window, the control moves below the name.
const NAME_WIDTH: f32 = 12.;
const APPEARANCES: [(Appearance, &str); 3] = [
    (Appearance::System, "Match macOS"),
    (Appearance::Light, "Light"),
    (Appearance::Dark, "Dark"),
];

struct SettingsView;

/// Shows the settings. A change applies at once.
pub fn open(window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        return;
    }
    let view = cx.new(|cx| {
        cx.observe_global::<Settings>(|_, cx| cx.notify()).detach();
        SettingsView
    });
    window.open_dialog(cx, move |dialog, window, _| {
        dialog
            .title("Settings")
            .w(dialog_width(WIDTH, window))
            .entrance(DialogEntrance::FadeSlide)
            .child(view.clone())
    });
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let values = Settings::get(cx);
        let has_recent = !values.recent.is_empty();
        let wrap = Switch::new("wrap-lines")
            .checked(values.wraps_lines)
            .accessibility_label("Wrap long lines")
            .on_click(|is_on: &bool, _, cx| {
                Settings::update(cx, |values| values.wraps_lines = *is_on);
            });
        let clear = Button::new("clear-recent")
            .outline()
            .small()
            .label("Clear")
            .accessibility_label("Clear the recent tools")
            .disabled(!has_recent)
            .on_click(|_, _, cx| Settings::update(cx, |values| values.recent.clear()));
        v_flex()
            .gap_4()
            .pt_2()
            .pb_1()
            .child(setting(
                "Appearance",
                "The colors of the window",
                appearance(values),
                cx,
            ))
            .child(setting(
                "Text size",
                "The size of all texts, in points",
                text_size(values),
                cx,
            ))
            .child(setting(
                "Wrap long lines",
                "A long line continues in the next row",
                wrap,
                cx,
            ))
            .child(setting(
                "Recent tools",
                "The start page shows the last tools",
                clear,
                cx,
            ))
    }
}

fn appearance(values: &Values) -> impl IntoElement + use<> {
    let selected = APPEARANCES
        .iter()
        .position(|(appearance, _)| *appearance == values.appearance);
    TabBar::new("appearance")
        .segmented()
        .small()
        .selected_index(selected.unwrap_or_default())
        .children(APPEARANCES.map(|(_, label)| Tab::new().label(label)))
        .on_click(|position: &usize, _, cx| {
            let (appearance, _) = APPEARANCES[*position];
            Settings::update(cx, |values| values.appearance = appearance);
        })
}

fn text_size(values: &Values) -> impl IntoElement + use<> {
    let size = values.text_size;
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

/// Shows the name of a setting next to its control.
fn setting(
    name: &'static str,
    explanation: &'static str,
    control: impl IntoElement,
    cx: &App,
) -> impl IntoElement {
    h_flex()
        .flex_wrap()
        .gap_x_4()
        .gap_y_2()
        .child(
            v_flex()
                .flex_1()
                .min_w(rems(NAME_WIDTH))
                .gap_0p5()
                .child(div().text_size(BODY).font_medium().child(name))
                .child(caption(explanation, cx)),
        )
        .child(div().flex_none().child(control))
}
