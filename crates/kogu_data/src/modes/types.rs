//! Creates type declarations.

use kogu_tool::{Control, Note, Problem, Report, Tone};

use super::{add_text, with_notes};
use crate::{
    document::{NO_TYPES, Source, plain, read},
    format::Format,
    shape::Shape,
    types,
};

/// Creates types that contain the values of the text. Each document of YAML is an example.
///
/// # Errors
///
/// Returns a problem with the place of the first error.
pub fn run(
    source: &Source,
    language: &str,
    name: &str,
    control: &Control,
) -> Result<Report, Problem> {
    let values = read(source, control)?;
    let mut notes = values.notes(&source.text, true);
    if source.format == Format::Xml {
        notes.push(plain(NO_TYPES));
    }
    let shape = Shape::of(&values.nodes, source.format == Format::Xml, control)?;
    let code = types::create(shape, language, name, control)?;
    if let Some(text) = code.loss {
        notes.push(Note {
            tone: Tone::Caution,
            text: text.to_owned(),
        });
    }
    let mut report = Report::new();
    add_text(&mut report, "Types", code.output, code.language, "types");
    Ok(with_notes(notes, report))
}
