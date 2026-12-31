//! The tool that shows and converts Markdown.

mod html;
mod plain;

use std::{fs, io::Read as _, path::Path};

use comrak::{Arena, Node, Options, nodes::NodeValue};
use kogu_tool::{
    Choice, Clip, Confidence, Control, Fact, Field, Group, Info, Input, Language, Part, Problem,
    Recognition, Report, Tone, Tool, format,
};
use unicode_segmentation::UnicodeSegmentation as _;

use crate::outcome::{self, sentence_list};

static INFO: Info = Info {
    id: "markdown",
    name: "Markdown",
    summary: "Preview Markdown, and convert it to HTML",
    group: Group::Text,
    keywords: &[
        "md",
        "gfm",
        "github",
        "html",
        "readme",
        "preview",
        "table of contents",
        "toc",
    ],
    icon: "file-text",
    contacts: None,
};

const PREVIEW: &str = "preview";
const HTML: &str = "html";
const PLAIN: &str = "plain";
const CONTENTS: &str = "contents";
const RESULTS: &[Choice] = &[
    Choice::new(PREVIEW, "Preview"),
    Choice::new(HTML, "HTML"),
    Choice::new(PLAIN, "Plain text"),
    Choice::new(CONTENTS, "Table of contents"),
];

/// The longest text in the preview, in bytes. The window lays out the complete preview.
const PREVIEW_LIMIT: usize = 1_000_000;
/// The largest number of names of removed parts in a note.
const NAMES_LIMIT: usize = 8;
/// The part of a text or of a file that the start page examines, in bytes.
const RECOGNIZED_START: u64 = 65_536;
const EXTENSIONS: &[&str] = &["md", "markdown", "mdown", "mkd"];

/// Shows and converts Markdown.
#[derive(Debug)]
pub struct Markdown;

impl Tool for Markdown {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn fields(&self, _: &Input) -> Vec<Field> {
        vec![
            Field::content("source", "Markdown", Language::Markdown)
                .hint("Type Markdown, or drop a file"),
            Field::choice("to", "Result", RESULTS),
        ]
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let source = outcome::read(input, "source")?;
        let (source, has_mark) = outcome::split_mark(&source);
        let arena = Arena::new();
        let options = options();
        let root = comrak::try_parse_document(&arena, source, &options, &|| control.is_canceled())
            .map_err(|_| Problem::canceled())?;
        control.check()?;
        let mut report = outcome::note_mark(Report::new(), has_mark);
        let to = input.choice("to");
        let front_matter = front_matter(root);
        if front_matter > 0 && to != CONTENTS {
            let text = "The result does not contain the metadata at the start of the source.";
            report = report.note(Tone::Plain, text);
        }
        match to {
            HTML => push_html(&mut report, root, &options)?,
            PLAIN => {
                let text = plain::text(root);
                let title = "Plain text";
                outcome::push_text(&mut report, title, text, Language::Plain, "document");
            }
            CONTENTS => {
                let headings = plain::headings(root);
                if headings.is_empty() {
                    return Ok(report.note(Tone::Plain, "The source has no heading."));
                }
                let text = plain::contents(&headings);
                let title = "Table of contents";
                outcome::push_text(&mut report, title, text, Language::Markdown, "contents");
            }
            _ => push_preview(&mut report, &source[front_matter..]),
        }
        control.check()?;
        Ok(report.facts("Information", facts(root, control)?))
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let input = Input::new("");
        match clip {
            Clip::Paths([path]) => {
                let extension = path.extension()?.to_str()?.to_lowercase();
                if !EXTENSIONS.contains(&extension.as_str()) || !path.is_file() {
                    return None;
                }
                let description = match file_title(path) {
                    Some(title) => format!("Markdown, {title}"),
                    None => "Markdown file".to_owned(),
                };
                let input = input.with("source", vec![path.clone()]);
                Some(Recognition::new(Confidence::Likely, description, input))
            }
            Clip::Text(text) => {
                let end = text.floor_char_boundary(usize::try_from(RECOGNIZED_START).ok()?);
                if !is_markdown(&text[..end]) {
                    return None;
                }
                let input = input.with("source", text);
                Some(Recognition::new(Confidence::Likely, "Markdown", input))
            }
            _ => None,
        }
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let text = "\
# Trail Notes

A small app for *hiking* routes. See the [guide](https://example.com/guide).

## Features

- [x] Offline maps
- [ ] Shared routes[^1]

| Route | Length |
| ----- | -----: |
| Lake  |   8 km |
| Ridge |  14 km |

```sh
trail start --route lake
```

<button onclick=\"start()\">Start</button>

[^1]: The next version contains ~~all~~ public routes.
";
        Some(Input::new(mode).with("source", text))
    }
}

/// Returns the options for the Markdown of GitHub.
fn options() -> Options<'static> {
    let mut options = Options::default();
    let extension = &mut options.extension;
    extension.strikethrough = true;
    extension.table = true;
    extension.autolink = true;
    extension.tasklist = true;
    extension.footnotes = true;
    extension.alerts = true;
    extension.front_matter_delimiter = Some("---".to_owned());
    // The function for the HTML removes the dangerous parts, and names them.
    options.render.r#unsafe = true;
    options.render.github_pre_lang = true;
    options
}

/// Returns the length of the metadata between two lines with `---`, in bytes.
fn front_matter(root: Node<'_>) -> usize {
    let first = root.first_child();
    first.map_or(0, |node| match &node.data.borrow().value {
        NodeValue::FrontMatter(text) => text.len(),
        _ => 0,
    })
}

fn push_html(report: &mut Report, root: Node<'_>, options: &Options<'_>) -> Result<(), Problem> {
    let html = html::format(root, options)
        .map_err(|_| Problem::new("The tool cannot write the HTML of the source."))?;
    let (html, removed) = html::clean(&html).map_err(|_| {
        let limit = format::number(html::DEPTH_LIMIT as u64);
        let text = format!("The HTML has more than {limit} elements inside each other.");
        Problem::new(text)
            .hint("Remove some of the nested quotes, lists, or elements.")
            .in_field("source")
    })?;
    if !removed.is_empty() {
        let removed = names(removed);
        let text = format!("The HTML does not contain unsafe or unknown parts: {removed}.");
        *report = std::mem::take(report).note(Tone::Caution, text);
    }
    outcome::push_text(report, "HTML", html, Language::Html, "document");
    Ok(())
}

/// Returns the first names as a list for a sentence.
fn names(mut names: Vec<String>) -> String {
    let others = names.len().saturating_sub(NAMES_LIMIT);
    if others > 0 {
        names.truncate(NAMES_LIMIT);
        names.push(format!("{} more", format::number(others as u64)));
    }
    sentence_list(&names)
}

/// Adds the preview. The window draws the text and never runs its HTML.
fn push_preview(report: &mut Report, source: &str) {
    let mut end = source.len();
    if end > PREVIEW_LIMIT {
        end = source.floor_char_boundary(PREVIEW_LIMIT);
        end = source[..end].rfind('\n').map_or(end, |index| index + 1);
        let limit = format::bytes(end as u64);
        let text = format!("The preview shows only the first {limit}.");
        *report = std::mem::take(report).note(Tone::Caution, text);
    }
    report.push(Part::Markdown(source[..end].to_owned()));
}

/// Counts the parts of a document.
fn facts(root: Node<'_>, control: &Control) -> Result<Vec<Fact>, Problem> {
    let (mut words, mut headings, mut links, mut images) = (0, 0, 0, 0);
    for (index, node) in root.descendants().enumerate() {
        if index % 1_024 == 0 {
            control.check()?;
        }
        match &node.data.borrow().value {
            NodeValue::Text(text) => words += text.unicode_words().count(),
            NodeValue::Code(code) => words += code.literal.unicode_words().count(),
            NodeValue::Heading(_) => headings += 1,
            NodeValue::Link(_) => links += 1,
            NodeValue::Image(_) => images += 1,
            _ => {}
        }
    }
    let number = |number: usize| format::number(number as u64);
    Ok(vec![
        Fact::new("Words", number(words)),
        Fact::new("Headings", number(headings)),
        Fact::new("Links", number(links)),
        Fact::new("Images", number(images)),
    ])
}

/// Returns the first heading at the start of a file.
fn file_title(path: &Path) -> Option<String> {
    let mut start = Vec::new();
    let file = fs::File::open(path).ok()?;
    file.take(RECOGNIZED_START).read_to_end(&mut start).ok()?;
    let start = String::from_utf8_lossy(&start);
    let (start, _) = outcome::split_mark(&start);
    let title = start.lines().find_map(|line| line.strip_prefix("# "))?;
    let title = title.trim();
    (!title.is_empty() && title.len() <= 100).then(|| title.to_owned())
}

/// Returns whether a text has several signs of Markdown. Comments in configuration files
/// look like headings, and other texts have lists, so the two signs are not sufficient.
fn is_markdown(text: &str) -> bool {
    let mut kinds = [false; 7];
    for line in text.lines() {
        let line = line.trim_start();
        let level = line.bytes().take_while(|byte| *byte == b'#').count();
        let is_heading = (1..=6).contains(&level) && line[level..].starts_with(' ');
        let is_rule = line.starts_with('|')
            && line.contains("--")
            && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '));
        kinds[0] |= is_heading && level > 1;
        kinds[1] |= line.starts_with("```");
        kinds[2] |= is_rule;
        kinds[3] |= line
            .split_once("](")
            .is_some_and(|(before, after)| before.contains('[') && after.contains(')'));
        kinds[4] |= is_heading;
        kinds[5] |= line.starts_with("- ") || line.starts_with("* ");
        kinds[6] |= line.matches("**").count() > 1;
    }
    let count = |kinds: &[bool]| kinds.iter().filter(|is_present| **is_present).count();
    let strong = count(&kinds[..4]);
    // A heading below the first level is already one of the strong signs.
    let weak = count(&kinds[4..]) - usize::from(kinds[0]);
    strong > 1 || (strong == 1 && weak > 0)
}

#[cfg(test)]
mod tests;
