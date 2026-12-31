//! The views of the parts. Each type of a part has a module.
//!
//! To add a type, implement [`Content`] here and [`Section`](crate::section::Section) in a
//! new module, and select the section in [`create`].

mod bytes;
mod diff;
mod download;
mod facts;
mod files;
mod find;
mod markdown;
mod marks;
mod meter;
mod note;
mod picture;
mod rows;
mod table;
mod text;
mod tree;
mod viewer;

use std::sync::Arc;

use gpui_kit::{App, Font, Hsla, Pixels, SharedString, TextRun, Window};
use kogu_tool::{
    Bytes, Diff, Download, Facts, Files, Marks, Meter, Note, Part, Picture, Report, Table, Text,
    Tree,
};

use crate::section::{AnySection, Content, Host, section};

/// Implements [`Content`] for types with a title.
macro_rules! contents {
    ($($type:ident: $title:expr),* $(,)?) => {
        $(impl Content for $type {
            fn of(part: &Part) -> Option<&Self> {
                match part {
                    Part::$type(content) => Some(content),
                    _ => None,
                }
            }

            fn title(&self) -> SharedString {
                let title: fn(&Self) -> SharedString = $title;
                title(self)
            }
        })*
    };
}

contents! {
    Bytes: |bytes| bytes.title.clone().into(),
    Diff: |diff| format!("{} and {}", diff.left, diff.right).into(),
    Download: |_| SharedString::default(),
    Facts: |facts| facts.title.clone().into(),
    Files: |files| files.title.clone().into(),
    Marks: |marks| marks.title.clone().into(),
    Meter: |meter| meter.title.clone().into(),
    Note: |_| SharedString::default(),
    Picture: |picture| picture.title.clone().into(),
    Table: |table| table.title.clone().into(),
    Text: |text| text.title.clone().into(),
    Tree: |tree| tree.title.clone().into(),
}

/// The content of [`Part::Markdown`].
impl Content for String {
    fn of(part: &Part) -> Option<&Self> {
        match part {
            Part::Markdown(content) => Some(content),
            _ => None,
        }
    }

    fn title(&self) -> SharedString {
        SharedString::default()
    }
}

/// Returns the title of a part of any type.
pub fn title(part: &Part) -> SharedString {
    match part {
        Part::Note(note) => note.title(),
        Part::Facts(facts) => facts.title(),
        Part::Text(text) => text.title(),
        Part::Table(table) => table.title(),
        Part::Picture(picture) => picture.title(),
        Part::Meter(meter) => meter.title(),
        Part::Marks(marks) => marks.title(),
        Part::Diff(diff) => diff.title(),
        Part::Tree(tree) => tree.title(),
        Part::Bytes(bytes) => bytes.title(),
        Part::Markdown(markdown) => markdown.title(),
        Part::Files(files) => files.title(),
        Part::Download(download) => download.title(),
    }
}

/// Creates the view of a part.
pub fn create(
    report: &Arc<Report>,
    index: usize,
    host: Host,
    window: &mut Window,
    cx: &mut App,
) -> Box<dyn AnySection> {
    let create = match &report.parts[index] {
        Part::Note(_) => section::<note::NoteSection>,
        Part::Facts(_) => section::<facts::FactsSection>,
        Part::Meter(_) => section::<meter::MeterSection>,
        Part::Download(_) => section::<download::DownloadSection>,
        Part::Text(_) => section::<text::TextSection>,
        Part::Table(_) => section::<table::TableSection>,
        Part::Picture(_) => section::<picture::PictureSection>,
        Part::Marks(_) => section::<marks::MarksSection>,
        Part::Diff(_) => section::<diff::DiffSection>,
        Part::Tree(_) => section::<tree::TreeSection>,
        Part::Bytes(_) => section::<bytes::BytesSection>,
        Part::Markdown(_) => section::<markdown::MarkdownSection>,
        Part::Files(_) => section::<files::FilesSection>,
    };
    create(report, index, host, window, cx)
}

/// Returns the width of a text without a line break.
pub fn text_width(
    text: impl Into<SharedString>,
    size: Pixels,
    font: Font,
    window: &Window,
) -> Pixels {
    let text = text.into();
    let run = TextRun {
        len: text.len(),
        font,
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let system = window.text_system();
    system.shape_line(text, size, &[run], None).width
}
