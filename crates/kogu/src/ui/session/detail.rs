//! The content of one event.

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    StatefulInteractiveElement as _, Styled as _, Window,
    base::TestSupportExt as _,
    component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex},
    div,
};
use kogu_report::ReportView;
use kogu_ui::{
    elements::{caption, code},
    theme::BODY,
};

use super::{
    SessionView,
    list::direction_icon,
    log::{Entry, clock_seconds, direction_name},
};

impl SessionView {
    /// Returns the selected event, or the last one.
    fn event(&self) -> Option<&Entry> {
        self.selected
            .and_then(|number| self.log.get(number))
            .or_else(|| self.log.last())
    }

    /// Shows the content of the selected event or of the last one.
    pub(super) fn show_event(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The list can remove the selected event.
        self.selected = self
            .selected
            .filter(|number| self.log.get(*number).is_some());
        let event = self.event();
        let number = event.map(|entry| entry.number);
        if self.shown == number {
            return;
        }
        let content = event.map(|entry| entry.content.clone());
        self.shown = number;
        self.report.update(cx, |report, cx| match content {
            Some(content) => report.show(content, window, cx),
            None => ReportView::clear(report, cx),
        });
    }

    pub(super) fn render_detail(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(event) = self.event() else {
            let text = caption("Select an event to see its content", cx).text_size(BODY);
            return h_flex()
                .size_full()
                .justify_center()
                .p_4()
                .child(text)
                .into_any_element();
        };
        let theme = cx.theme();
        let (icon, color) = direction_icon(event.direction, cx);
        let direction = direction_name(event.direction);
        let time = clock_seconds(event.time);
        let has_content = !event.content.parts.is_empty();
        let title = v_flex()
            .id("event-title")
            .test_support()
            .role(Role::Heading)
            .aria_label(event.title.clone())
            .flex_none()
            .max_h_1_3()
            .overflow_y_scroll()
            .gap_1()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .text_size(BODY)
                    .child(
                        Icon::new(icon)
                            .small()
                            .flex_none()
                            .mt_0p5()
                            .text_color(color),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_medium()
                            .child(event.title.clone()),
                    )
                    .child(caption(format!("{direction} at {time}"), cx).flex_none()),
            )
            .children((!event.detail.is_empty()).then(|| {
                code(event.detail.clone(), cx)
                    .text_size(BODY)
                    .text_color(theme.muted_foreground)
            }));
        v_flex()
            .size_full()
            .min_w_0()
            .child(title)
            .child(if has_content {
                div()
                    .flex_1()
                    .min_h_0()
                    .child(self.report.clone())
                    .into_any_element()
            } else {
                caption("The event has no more content", cx)
                    .text_size(BODY)
                    .px_4()
                    .py_3()
                    .into_any_element()
            })
            .into_any_element()
    }
}
