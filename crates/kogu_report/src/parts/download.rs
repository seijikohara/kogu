//! A file that the user can save.

use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, Window,
    base::TestTextExt as _,
    component::{
        Icon, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div, text,
};
use kogu_tool::{Download, format};
use kogu_ui::{
    assets::IconName,
    elements::{caption, quiet_icon},
    theme::BODY,
};

use crate::{
    actions::save,
    section::{Host, PartOf, Section},
};

pub struct DownloadSection {
    download: PartOf<Download>,
}

impl Section for DownloadSection {
    type Content = Download;

    fn new(download: PartOf<Download>, _: Host, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { download }
    }

    fn update(&mut self, download: PartOf<Download>, _: &mut Window, cx: &mut Context<Self>) {
        self.download = download;
        cx.notify();
    }
}

impl Render for DownloadSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let download = &*self.download;
        let size = format::bytes(download.content.len() as u64);
        let detail = if download.detail.is_empty() {
            size
        } else {
            format!("{}, {size}", download.detail)
        };
        h_flex()
            .id("download")
            .gap_3()
            .px_4()
            .py_2()
            .child(quiet_icon(IconName::File, cx).flex_none())
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(BODY)
                            .font_semibold()
                            .truncate()
                            .child(text!(download.file_name.clone()))
                            .test_text(download.file_name.clone()),
                    )
                    .child(caption(detail.clone(), cx).test_text(detail)),
            )
            .child(
                Button::new("save")
                    .primary()
                    .small()
                    .flex_none()
                    .icon(Icon::new(IconName::Download))
                    .label("Save…")
                    .accessibility_label(format!("Save…, {}", download.file_name))
                    .on_click(cx.listener(|this, _, window, cx| {
                        let content = this.download.content.clone();
                        save(&this.download.file_name, false, move || content, window, cx);
                    })),
            )
    }
}
