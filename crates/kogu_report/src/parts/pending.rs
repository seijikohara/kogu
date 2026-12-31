//! The view of a part whose type has no section yet. It shows only the title.

use gpui_kit::{Context, IntoElement, Render, Window, div};

use crate::section::{Content, Header, Host, PartOf, Section};

pub struct Pending<T> {
    part: PartOf<T>,
}

impl<T: Content> Section for Pending<T> {
    type Content = T;

    fn new(part: PartOf<T>, _: Host, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { part }
    }

    fn update(&mut self, part: PartOf<T>, _: &mut Window, cx: &mut Context<Self>) {
        self.part = part;
        cx.notify();
    }

    fn header(&self, _: &mut Window, _: &mut Context<Self>) -> Header {
        Header {
            title: self.part.title(),
            ..Header::default()
        }
    }
}

impl<T: Content> Render for Pending<T> {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}
