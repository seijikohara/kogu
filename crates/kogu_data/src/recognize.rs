//! Finds structured data on the start page.

use std::path::PathBuf;

use kogu_tool::{Clip, Confidence, Control, Input, Problem, Recognition, format as texts};

use crate::{
    format::{Format, detect},
    json,
    stack::with_large_stack,
    toml,
    tool::{COMPARE_MODE, FORMAT_MODE, OTHER, SOURCE},
    value::{Kind, Node, measure},
    xml, yaml,
};

/// The highest number of bytes that the start page reads completely. A longer text would
/// need more than some milliseconds.
const MAX_READ: usize = 1_000_000;

/// Returns what a value is, or `None` if it is not structured data.
pub fn recognize(clip: Clip<'_>) -> Option<Recognition> {
    match clip {
        Clip::Text(text) => {
            let (confidence, description) = describe(text)?;
            let input = Input::new(FORMAT_MODE).with(SOURCE, text);
            Some(Recognition::new(confidence, description, input))
        }
        Clip::Paths(paths) => file(paths),
        Clip::Picture(_) => None,
    }
}

fn file(paths: &[PathBuf]) -> Option<Recognition> {
    if let [left, right] = paths {
        let formats = [Format::from_path(left)?, Format::from_path(right)?];
        let input = Input::new(COMPARE_MODE)
            .with(SOURCE, vec![left.clone()])
            .with(OTHER, vec![right.clone()]);
        let description = format!("{} file and {} file", formats[0].name(), formats[1].name());
        return Some(Recognition::new(Confidence::Likely, description, input));
    }
    let [path] = paths else {
        return None;
    };
    let format = Format::from_path(path)?;
    let input = Input::new(FORMAT_MODE).with(SOURCE, paths.to_vec());
    let description = format!("{} file", format.name());
    Some(Recognition::new(Confidence::Likely, description, input))
}

fn describe(text: &str) -> Option<(Confidence, String)> {
    let is_long = text.len() > MAX_READ;
    let start = text.trim_start_matches('\u{feff}').trim_start();
    let is_object = |open, close| start.starts_with(open) && start.ends_with(close);
    let is_json = is_object('{', '}')
        || is_object('[', ']')
        || start.starts_with("//")
        || start.starts_with("/*");
    let is_xml = is_object('<', '>');
    if is_long {
        // The signs at both ends show the format of a long text.
        let format = match (is_json, is_xml) {
            (true, _) => Format::Json,
            (_, true) => Format::Xml,
            _ => return None,
        };
        let size = texts::bytes(text.len() as u64);
        return Some((Confidence::Likely, format!("{}, {size}", format.name())));
    }
    let control = Control::default();
    let result = with_large_stack(|| {
        Ok(if is_xml {
            xml_description(text, &control).ok()
        } else if is_json && let Ok(json) = json::read(text, &control) {
            json_description(&json.root, &control).ok()
        } else {
            lines_description(text, &control)
        })
    });
    result.ok().flatten()
}

fn xml_description(text: &str, control: &Control) -> Result<(Confidence, String), Problem> {
    let tree = xml::read(text, control)?;
    let elements = tree
        .nodes
        .iter()
        .filter(|node| matches!(node.kind, xml::XmlKind::Element(_)))
        .count();
    let elements = texts::count(elements, "element");
    Ok((Confidence::Certain, format!("XML with {elements}")))
}

fn json_description(root: &Node, control: &Control) -> Result<(Confidence, String), Problem> {
    let keys = measure(root, control)?.keys;
    let description = match &root.kind {
        Kind::List(items) if keys == 0 => {
            format!(
                "JSON list with {} values",
                texts::number(items.len() as u64)
            )
        }
        _ => format!("JSON with {}", texts::count(keys, "key")),
    };
    Ok((Confidence::Certain, description))
}

/// Describes a text in a format that has a line for each entry. Many other texts have the
/// same form, so the confidence is lower.
fn lines_description(text: &str, control: &Control) -> Option<(Confidence, String)> {
    let (format, node) = match detect(text)? {
        Format::Toml => (Format::Toml, toml::read(text, control).ok()?),
        Format::Yaml => {
            let stream = yaml::read(text, control).ok()?;
            let keys = yaml::inspect(&stream).0.keys;
            if keys < 2 {
                return None;
            }
            let keys = texts::count(keys, "key");
            return Some((Confidence::Likely, format!("YAML with {keys}")));
        }
        _ => return None,
    };
    let keys = measure(&node, control).ok()?.keys;
    let keys = (keys > 0).then(|| texts::count(keys, "key"))?;
    Some((Confidence::Likely, format!("{} with {keys}", format.name())))
}
