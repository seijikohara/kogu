//! A bar that shows a part of a whole.

use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, Role,
    StatefulInteractiveElement as _, Styled as _, Window,
    base::{TestSupportExt as _, TestTextExt as _},
    component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _, h_flex},
    div, px, relative,
};
use kogu_tool::{Meter, Tone};
use kogu_ui::theme::{BODY, tone_color, tone_icon};

use crate::section::{Host, PartOf, Section};

const BAR_HEIGHT: f32 = 6.;
/// The bar shrinks to the width before the title and the value lose characters.
const MINIMUM_BAR_WIDTH: f32 = 80.;
/// A wider bar gives no more information.
const MAXIMUM_BAR_WIDTH: f32 = 320.;

/// Shows a measured value.
///
/// The component `Progress` tells VoiceOver that a job runs. The role here is a meter.
pub struct MeterSection {
    meter: PartOf<Meter>,
}

impl Section for MeterSection {
    type Content = Meter;

    fn new(meter: PartOf<Meter>, _: Host, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { meter }
    }

    fn update(&mut self, meter: PartOf<Meter>, _: &mut Window, cx: &mut Context<Self>) {
        self.meter = meter;
        cx.notify();
    }
}

impl Render for MeterSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let meter = &*self.meter;
        // A tool can divide by zero. The bar is empty then.
        let share = if meter.share.is_finite() {
            meter.share.clamp(0., 1.)
        } else {
            0.
        };
        let color = match meter.tone {
            Tone::Plain => theme.muted_foreground,
            tone => tone_color(tone, cx),
        };
        h_flex()
            .id("meter")
            .test_support()
            .role(Role::Meter)
            // VoiceOver does not read the value of every role, so the name contains the value.
            .aria_label(format!("{}: {}", meter.title, meter.value))
            .aria_value(meter.value.clone())
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(1.)
            .aria_numeric_value(f64::from(share))
            .min_h_10()
            .gap_3()
            .px_4()
            .py_1p5()
            .text_size(BODY)
            .child(
                div()
                    .min_w_0()
                    .font_semibold()
                    .child(meter.title.clone())
                    .test_text(meter.title.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(MINIMUM_BAR_WIDTH))
                    .max_w(px(MAXIMUM_BAR_WIDTH))
                    .h(px(BAR_HEIGHT))
                    .bg(theme.secondary)
                    .child(div().h_full().w(relative(share)).bg(color)),
            )
            .child(
                h_flex()
                    .min_w_0()
                    .gap_1p5()
                    .children(
                        tone_icon(meter.tone)
                            .map(|icon| Icon::new(icon).small().flex_none().text_color(color)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .child(meter.value.clone())
                            .test_text(meter.value.clone()),
                    ),
            )
    }
}
