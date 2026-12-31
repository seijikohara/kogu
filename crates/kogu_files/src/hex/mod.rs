//! The hex editor.
//!
//! [`Document`] is the model of the editor. It keeps the changes in the memory until
//! [`Document::save`] writes them. [`Content`] is a cheap copy of the present bytes for
//! the drawing, the search, and a background thread.

mod base;
mod content;
mod document;
mod save;
#[cfg(test)]
mod save_tests;
mod search;
#[cfg(test)]
mod search_tests;
#[cfg(test)]
mod tests;
mod values;

use kogu_tool::{
    Bytes, Clip, Confidence, Control, Fact, Field, Group, Info, Input, Problem, Recognition,
    Report, Tool, Wants, format,
};

pub use content::Content;
pub use document::{Change, Document, SIZE_LIMIT};
pub use save::Saved;
pub use search::{Direction, Found, Needle, parse_hexadecimal};
pub use values::{NumberValue, Values};

static INFO: Info = Info {
    id: "hex",
    name: "Hex Editor",
    summary: "Look at and change the bytes of a file",
    group: Group::Files,
    keywords: &["hexadecimal", "bytes", "binary", "hex dump", "patch"],
    icon: "file-digit",
    contacts: None,
};

/// The number of bytes in the result of the tool. The editor shows all of them.
const BYTES_SHOWN: u64 = 65_536;

/// Shows the start of a file. The window replaces the tool with the editor.
#[derive(Debug)]
pub struct HexEditor;

impl Tool for HexEditor {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![Field::paths("source", "File", Wants::File)]
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        control.check()?;
        let path = input.paths("source").first();
        let path = path.ok_or_else(|| Problem::new("There is no file."))?;
        let content = Document::open(path)?.content();
        let bytes = content.read(0..BYTES_SHOWN)?;
        let title = if content.len() > BYTES_SHOWN {
            format!("First {}", format::bytes(BYTES_SHOWN))
        } else {
            "Content".to_owned()
        };
        Ok(Report::new()
            .facts(
                "File",
                vec![Fact::new("Size", format::bytes(content.len()))],
            )
            .with(Bytes {
                title,
                content: bytes.into(),
                start: 0,
            }))
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Paths([path]) = clip else {
            return None;
        };
        let metadata = std::fs::metadata(path).ok()?;
        if !metadata.is_file() || metadata.len() > SIZE_LIMIT {
            return None;
        }
        let description = format!("File with {}", format::bytes(metadata.len()));
        let input = Input::new("").with("source", vec![path.clone()]);
        Some(Recognition::new(Confidence::Possible, description, input))
    }
}
