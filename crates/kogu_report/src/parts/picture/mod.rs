//! An image on a pattern that shows its transparent parts.

mod decode;

use gpui_kit::{
    AnyElement, App, AppContext as _, ClipboardItem, Context, Image, ImageFormat,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, StyledImage as _, Task, Window,
    base::{TestSupportExt as _, TestTextExt as _},
    checkerboard,
    component::ActiveTheme as _,
    div, img, px, text,
};
use kogu_tool::{Clipping, Picture, format};
use kogu_ui::theme::BODY;

use self::decode::{Decoded, decode, format_name, format_of};
use crate::{
    ReportEvent,
    actions::{copy_button, copy_item, save, save_button, use_button},
    section::{Content as _, Header, Host, PartOf, Section},
};

/// The side of a square in the pattern.
const SQUARE: f32 = 8.;

pub struct PictureSection {
    picture: PartOf<Picture>,
    host: Host,
    /// `None` for a file that is not an image.
    format: Option<ImageFormat>,
    state: State,
    /// A new picture replaces the task, so an old result cannot arrive late.
    task: Option<Task<()>>,
}

enum State {
    Loading,
    Ready(Decoded),
    Failed,
}

impl Section for PictureSection {
    type Content = Picture;

    fn new(picture: PartOf<Picture>, host: Host, _: &mut Window, cx: &mut Context<Self>) -> Self {
        // The window keeps the pixels of an image until the app removes them.
        cx.on_release(|this, cx| this.replace(State::Failed, cx))
            .detach();
        let mut this = Self {
            picture,
            host,
            format: None,
            state: State::Loading,
            task: None,
        };
        this.load(cx);
        this
    }

    fn update(&mut self, picture: PartOf<Picture>, _: &mut Window, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.picture, picture);
        if old.content != self.picture.content {
            // The previous picture stays visible until the new one is ready.
            self.load(cx);
        }
    }

    fn header(&self, _: &mut Window, cx: &mut Context<Self>) -> Header {
        let name = self.name();
        let mut actions = Vec::new();
        if let Some(format) = self.format {
            let copy = copy_button(&name).on_click(cx.listener(move |this, _, window, cx| {
                let image = Image::from_bytes(format, this.picture.content.to_vec());
                copy_item(ClipboardItem::new_image(&image), &this.name(), window, cx);
            }));
            actions.push(copy.into_any_element());
        }
        let save = save_button(&name).on_click(cx.listener(|this, _, window, cx| {
            let content = this.picture.content.clone();
            save(&this.picture.file_name, false, move || content, window, cx);
        }));
        let use_picture = use_button(&name).on_click(cx.listener(|this, _, _, cx| {
            let clipping = Clipping::Picture(this.picture.content.clone());
            this.host.emit(ReportEvent::Use(clipping), cx);
        }));
        actions.extend([save, use_picture].map(IntoElement::into_any_element));
        Header {
            title: self.picture.title(),
            info: self.info(),
            actions,
        }
    }
}

impl PictureSection {
    /// Returns the name for the messages and the labels.
    fn name(&self) -> SharedString {
        if self.picture.title.is_empty() {
            "the picture".into()
        } else {
            self.picture.title()
        }
    }

    fn info(&self) -> SharedString {
        let bytes = format::bytes(self.picture.content.len() as u64);
        let Some(name) = self.format.map(format_name) else {
            return bytes.into();
        };
        match &self.state {
            State::Ready(decoded) => {
                let number = |side: u32| format::number(side.into());
                let (width, height) = (number(decoded.size.width), number(decoded.size.height));
                format!("{name}, {width} × {height}, {bytes}").into()
            }
            State::Loading | State::Failed => format!("{name}, {bytes}").into(),
        }
    }

    /// Reads the pixels in the background.
    fn load(&mut self, cx: &mut Context<Self>) {
        self.format = format_of(&self.picture.content);
        let Some(format) = self.format else {
            self.task = None;
            self.replace(State::Failed, cx);
            cx.notify();
            return;
        };
        let content = self.picture.content.clone();
        let renderer = cx.svg_renderer();
        let decoded = cx.background_spawn(async move { decode(&content, format, &renderer) });
        self.task = Some(cx.spawn(async move |this, cx| {
            let state = decoded.await.map_or(State::Failed, State::Ready);
            // The owner can remove the result before the end of the task.
            let _ = this.update(cx, |this, cx| {
                this.replace(state, cx);
                cx.notify();
            });
        }));
    }

    fn replace(&mut self, state: State, cx: &mut App) {
        if let State::Ready(old) = std::mem::replace(&mut self.state, state) {
            cx.drop_image(old.image, None);
        }
    }

    fn render_picture(&self, decoded: &Decoded, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let (width, height) = (decoded.shown.width as f32, decoded.shown.height as f32);
        div()
            .id("picture")
            .test_support()
            .role(Role::Image)
            .aria_label(self.name())
            .w_full()
            .max_w(px(width))
            .aspect_ratio(width / height)
            .bg(checkerboard(theme.border, SQUARE))
            .child(
                img(decoded.image.clone())
                    .size_full()
                    .object_fit(gpui_kit::ObjectFit::Fill),
            )
            .into_any_element()
    }
}

impl Render for PictureSection {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let message = match &self.state {
            State::Ready(decoded) => {
                return div().p_4().child(self.render_picture(decoded, cx));
            }
            State::Loading => "Reading the picture…",
            State::Failed => {
                "Kogu cannot show the file as a picture. Save the file, and open it in another app."
            }
        };
        let text = div()
            .text_size(BODY)
            .text_color(cx.theme().muted_foreground)
            .child(text!(message))
            .test_text(message);
        div().px_4().py_2().child(text)
    }
}
