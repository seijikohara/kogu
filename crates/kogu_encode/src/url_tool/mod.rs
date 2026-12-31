//! The tool that reads, encodes, and decodes URLs.

mod host;
mod link;

use kogu_tool::{
    Cell, Choice, Clip, Column, Confidence, Control, Fact, Field, Group, Info, Input, Language,
    Part, Problem, Recognition, Report, Table, Text, Tone, Tool, format, place,
};

use crate::{outcome, percent};
use link::Link;

static INFO: Info = Info {
    id: "url",
    name: "URL",
    summary: "Read, encode, and decode URLs",
    group: Group::Encode,
    keywords: &["uri", "link", "query", "percent", "utm", "punycode", "idn"],
    icon: "link",
    contacts: None,
};

const READ: &str = "read";
const ENCODE: &str = "encode";
const DECODE: &str = "decode";
const MODES: &[Choice] = &[
    Choice::new(READ, "Read"),
    Choice::new(ENCODE, "Encode"),
    Choice::new(DECODE, "Decode"),
];

const PARTS: &[Choice] = &[
    Choice::new("query", "Query value"),
    Choice::new("path", "Path segment"),
    Choice::new("form", "Form value"),
    Choice::new("url", "Complete URL"),
];

/// The highest number of rows in a table of the window.
const ROWS_LIMIT: usize = 100_000;
/// The highest number of warnings about single lines. More warnings hide the table.
const CAUTIONS_LIMIT: usize = 5;
/// The highest number of encodings that the tool removes from one text.
const ROUNDS_LIMIT: usize = 5;
/// The longest URL that the start page recognizes, in bytes.
const RECOGNIZED_LENGTH: usize = 65_536;
/// The fewest escapes in a text that the start page recognizes. A percent sign before two
/// digits also occurs in other texts.
const RECOGNIZED_ESCAPES: usize = 2;

/// Reads, encodes, and decodes URLs.
#[derive(Debug)]
pub struct Url;

impl Tool for Url {
    fn info(&self) -> &'static Info {
        &INFO
    }

    fn modes(&self) -> &'static [Choice] {
        MODES
    }

    fn fields(&self, input: &Input) -> Vec<Field> {
        match input.mode() {
            ENCODE => vec![
                Field::text("source", "Text", Language::Plain).hint("Type the text to encode"),
                Field::choice("part", "Use as", PARTS),
                Field::switch("per_line", "Each line", false),
            ],
            DECODE => vec![
                Field::text("source", "Encoded text", Language::Plain)
                    .hint("Paste a text with escapes such as %20"),
                Field::switch("plus_is_space", "Plus is a space", false),
            ],
            _ => vec![
                Field::text("source", "URL", Language::Plain)
                    .hint("Paste a URL, or one URL in each line"),
            ],
        }
    }

    fn run(&self, input: &Input, control: &Control) -> Result<Report, Problem> {
        let source = input.text("source");
        match input.mode() {
            ENCODE => encode(
                source,
                input.choice("part"),
                input.is_on("per_line"),
                control,
            ),
            DECODE => decode(source, input.is_on("plus_is_space")),
            _ => read(source, control),
        }
    }

    fn recognize(&self, clip: Clip<'_>) -> Option<Recognition> {
        let Clip::Text(text) = clip else {
            return None;
        };
        let (mode, description) = recognize(text)?;
        let input = Input::new(mode).with("source", text);
        Some(Recognition::new(Confidence::Likely, description, input))
    }

    fn example(&self, mode: &'static str) -> Option<Input> {
        let source = match mode {
            ENCODE => "coffee & cake in 東京",
            DECODE => "coffee%20%26%20cake%20in%20%E6%9D%B1%E4%BA%AC",
            _ => {
                "https://shop.example.com:8443/search?q=red+shoes&size=42&utm_source=newsletter&utm_medium=email#results"
            }
        };
        Some(Input::new(mode).with("source", source))
    }
}

fn read(source: &str, control: &Control) -> Result<Report, Problem> {
    let mut lines = source.lines().filter(|line| !line.trim().is_empty());
    let first = lines.next().unwrap_or_default();
    if lines.next().is_some() {
        return read_lines(source, control);
    }
    let start = source.find(first.trim()).unwrap_or_default();
    let link = Link::parse(first).ok_or_else(|| {
        Problem::new("The text is not a URL.")
            .hint("Start with a scheme and a host, such as https://example.com.")
            .in_field("source")
            .at(start..start + first.trim().len())
    })?;
    Ok(read_link(&link))
}

fn read_link(link: &Link) -> Report {
    let url = &link.url;
    let mut report = Report::new();
    if link.has_new_scheme {
        report = report.note(
            Tone::Plain,
            "The text has no scheme, so the tool reads it as an https URL.",
        );
    }
    for caution in cautions(link) {
        report = report.note(Tone::Caution, caution);
    }
    let mut facts = vec![Fact::new("Scheme", url.scheme())];
    if !url.username().is_empty() {
        facts.push(Fact::new("User", link::readable(url.username(), false)));
    }
    if let Some(password) = url.password() {
        let password = link::readable(password, false);
        facts.push(Fact::new("Password", password).secret().tone(Tone::Caution));
    }
    if let Some(name) = link.host() {
        let ascii = url.host_str().unwrap_or_default();
        let is_different = name != ascii;
        let tone = if host::suspicion(&name).is_some() {
            Tone::Caution
        } else {
            Tone::Plain
        };
        facts.push(Fact::new("Host", name).tone(tone));
        if is_different {
            facts.push(Fact::new("ASCII host", ascii));
        }
    }
    if let Some(port) = url.port_or_known_default() {
        let fact = Fact::new("Port", port.to_string());
        facts.push(if url.port().is_none() {
            fact.note("default")
        } else {
            fact
        });
    }
    if !url.path().is_empty() {
        facts.push(Fact::new("Path", link::readable(url.path(), false)));
    }
    if let Some(fragment) = url.fragment() {
        facts.push(Fact::new("Fragment", link::readable(fragment, false)));
    }
    report = report.facts("Parts", facts);
    let parameters = link.parameters();
    if parameters.is_empty() {
        return report;
    }
    let has_tracker = parameters.iter().any(|parameter| parameter.is_tracker);
    let mut columns = vec![Column::code("Name"), Column::code("Value")];
    if has_tracker {
        columns.push(Column::new("Purpose"));
    }
    let row = |parameter: link::Parameter| {
        let mut row = vec![Cell::from(parameter.name), Cell::from(parameter.value)];
        if has_tracker {
            row.push(tracking(parameter.is_tracker));
        }
        row
    };
    let rows = parameters.into_iter().map(row).collect();
    report.push(Table {
        title: "Query".to_owned(),
        columns,
        rows,
    });
    if has_tracker {
        let title = "URL without tracking";
        let text = Text::new(title, link.without_trackers(), Language::Plain, "url");
        // The URL still contains its password.
        report.push(if url.password().is_some() {
            text.secret()
        } else {
            text
        });
    }
    report
}

fn tracking(is_tracker: bool) -> Cell {
    if is_tracker {
        Cell::from("Tracking").tone(Tone::Caution)
    } else {
        Cell::default()
    }
}

/// Returns what the user must check in a URL, as complete sentences.
fn cautions(link: &Link) -> Vec<String> {
    let mut cautions = Vec::new();
    let host = link.host().unwrap_or_default();
    let user = link::readable(link.url.username(), false);
    if user.contains('.') && !host.is_empty() {
        cautions.push(format!(
            "The text before the sign @ is a user name. The URL opens the host \"{host}\"."
        ));
    }
    if link.url.password().is_some() {
        cautions.push("The URL contains a password.".to_owned());
    }
    cautions.extend(host::suspicion(&host));
    cautions
}

/// Reads one URL in each line.
fn read_lines(source: &str, control: &Control) -> Result<Report, Problem> {
    let mut rows = Vec::new();
    let mut cleaned = Vec::new();
    let mut cautions = Vec::new();
    let (mut lines, mut wrong) = (0, 0);
    let (mut has_tracker, mut has_password) = (false, false);
    for (index, line) in source.lines().enumerate() {
        control.check()?;
        let number = index + 1;
        if line.trim().is_empty() {
            cleaned.push(String::new());
            continue;
        }
        lines += 1;
        let position = Cell::ordered(number.to_string(), number as f64);
        let Some(link) = Link::parse(line) else {
            wrong += 1;
            cleaned.push(line.to_owned());
            let mut row = vec![position];
            row.resize(5, Cell::default());
            row.push(Cell::from("Not a URL").tone(Tone::Bad));
            rows.push(row);
            continue;
        };
        for caution in self::cautions(&link) {
            cautions.push(format!("Line {number}: {caution}"));
        }
        let parameters = link.parameters();
        let is_tracked = parameters.iter().any(|parameter| parameter.is_tracker);
        has_tracker |= is_tracked;
        has_password |= link.url.password().is_some();
        let amount = parameters.len();
        rows.push(vec![
            position,
            link.url.scheme().into(),
            link.host().unwrap_or_default().into(),
            link::readable(link.url.path(), false).into(),
            Cell::ordered(amount.to_string(), amount as f64),
            tracking(is_tracked),
        ]);
        cleaned.push(link.without_trackers().into());
    }
    if wrong == lines {
        return Err(Problem::new("No line contains a URL.")
            .hint("Start each line with a scheme and a host, such as https://example.com.")
            .in_field("source"));
    }
    let mut report = Report::new();
    if wrong > 0 {
        let verb = if wrong == 1 {
            "is not a URL"
        } else {
            "are not URLs"
        };
        let text = format!(
            "{} of {} {verb}.",
            format::number(wrong as u64),
            format::count(lines, "line")
        );
        report = report.note(Tone::Caution, text);
    }
    for caution in cautions.iter().take(CAUTIONS_LIMIT) {
        report = report.note(Tone::Caution, caution);
    }
    if cautions.len() > CAUTIONS_LIMIT {
        let more = format::number((cautions.len() - CAUTIONS_LIMIT) as u64);
        report = report.note(Tone::Caution, format!("The text has {more} more warnings."));
    }
    if rows.len() > ROWS_LIMIT {
        rows.truncate(ROWS_LIMIT);
        let limit = format::number(ROWS_LIMIT as u64);
        report = report.note(
            Tone::Caution,
            format!("The table contains only the first {limit} URLs."),
        );
    }
    report.push(Table {
        title: "URLs".to_owned(),
        columns: vec![
            Column::number("Line"),
            Column::code("Scheme"),
            Column::code("Host"),
            Column::code("Path"),
            Column::number("Parameters"),
            Column::new("Information"),
        ],
        rows,
    });
    if has_tracker {
        outcome::push_text(
            &mut report,
            "URLs without tracking",
            cleaned.join("\n"),
            Language::Plain,
            "urls",
        );
        for part in &mut report.parts {
            if let Part::Text(text) = part {
                text.is_secret = has_password;
            }
        }
    }
    Ok(report)
}

fn encode(
    source: &str,
    part: &str,
    is_per_line: bool,
    control: &Control,
) -> Result<Report, Problem> {
    let is_unreserved = link::is_unreserved;
    let encode = |text: &str| match part {
        // RFC 3986 allows more characters in a path than in a value of a query.
        "path" => percent::encode(text, false, |byte| {
            is_unreserved(byte) || b"!$&'()*+,;=:@".contains(&byte)
        }),
        // The URL Standard defines the characters of a form.
        "form" => percent::encode(text, false, |byte| {
            byte.is_ascii_alphanumeric() || b"*-._".contains(&byte)
        })
        .replace("%20", "+"),
        "url" => link::encode_complete(text),
        _ => percent::encode(text, false, is_unreserved),
    };
    let encoded = if is_per_line {
        let mut lines = Vec::new();
        for line in source.lines() {
            control.check()?;
            lines.push(encode(line));
        }
        lines.join("\n")
    } else {
        encode(source)
    };
    let mut report = Report::new();
    outcome::push_text(
        &mut report,
        "Encoded text",
        encoded,
        Language::Plain,
        "encoded",
    );
    Ok(report)
}

fn decode(source: &str, plus_is_space: bool) -> Result<Report, Problem> {
    let decoded = percent::decode(source, plus_is_space);
    let text = String::from_utf8(decoded.bytes).map_err(|error| {
        let position = error.utf8_error().valid_up_to();
        Problem::new("The escapes contain bytes that are not UTF-8 text.")
            .hint("Check whether the text is complete, or whether it has another encoding.")
            .in_field("source")
            .at(percent::source_range(source, position))
    })?;
    let mut report = Report::new();
    if let Some(first) = decoded.strays.first() {
        let (line, column) = place::line_and_column(source, *first);
        let amount = format::count(decoded.strays.len(), "percent sign");
        report = report.note(
            Tone::Caution,
            format!(
                "The text contains {amount} without two hexadecimal digits. The first one is at line {line}, column {column}."
            ),
        );
    }
    let further = decode_further(&text, plus_is_space);
    if let Some((_, rounds)) = &further {
        let times = match rounds {
            1 => "twice".to_owned(),
            rounds => format!("{} times", rounds + 1),
        };
        report = report.note(
            Tone::Caution,
            format!("The result still contains escapes. The text was encoded {times}."),
        );
    }
    outcome::push_text(&mut report, "Text", text, Language::Plain, "decoded");
    if let Some((text, _)) = further {
        outcome::push_text(
            &mut report,
            "Text without all escapes",
            text,
            Language::Plain,
            "decoded",
        );
    }
    Ok(report)
}

/// Removes further encodings from a decoded text. The function returns the text and the
/// number of the removed encodings.
fn decode_further(text: &str, plus_is_space: bool) -> Option<(String, usize)> {
    let mut result = None;
    for round in 1..=ROUNDS_LIMIT {
        let present = result
            .as_ref()
            .map_or(text, |(text, _): &(String, usize)| text);
        let decoded = percent::decode(present, plus_is_space);
        if decoded.escapes == 0 {
            break;
        }
        let Ok(text) = String::from_utf8(decoded.bytes) else {
            break;
        };
        result = Some((text, round));
    }
    result
}

/// Returns the mode and a description for a URL or for a text with escapes.
fn recognize(text: &str) -> Option<(&'static str, String)> {
    let start = &text[..text.floor_char_boundary(RECOGNIZED_LENGTH)];
    let has_scheme = start
        .split_once("://")
        .is_some_and(|(scheme, _)| is_scheme(scheme));
    if has_scheme {
        if start.len() < text.len() || text.contains(char::is_whitespace) {
            return None;
        }
        let host = Link::parse(text)?.host().filter(|host| !host.is_empty())?;
        return Some((READ, format!("URL, {host}")));
    }
    if !start.contains('%') {
        return None;
    }
    // The end of a long text can be inside an escape.
    let end = match start.rfind('%') {
        Some(last) if start.len() < text.len() && last + 3 > start.len() => last,
        _ => start.len(),
    };
    let decoded = percent::decode(&start[..end], false);
    let valid = match std::str::from_utf8(&decoded.bytes) {
        Ok(valid) => valid,
        // The end can also be inside a character.
        Err(error) if start.len() < text.len() && error.error_len().is_none() => {
            std::str::from_utf8(&decoded.bytes[..error.valid_up_to()]).ok()?
        }
        Err(_) => return None,
    };
    // A format of `printf`, such as `%02d`, becomes a control character.
    let is_control = |c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t');
    let is_encoded = decoded.escapes >= RECOGNIZED_ESCAPES && !valid.contains(is_control);
    is_encoded.then(|| (DECODE, "Text with URL escapes".to_owned()))
}

/// Returns whether a text follows the rules of RFC 3986 for a scheme.
fn is_scheme(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"+-.".contains(&c))
}

#[cfg(test)]
mod tests {
    use kogu_tool::testing;

    use super::*;

    fn read(source: &str) -> Result<Report, Problem> {
        testing::run(&Url, Input::new("read").with("source", source))
    }

    fn notes(report: &Report) -> Vec<(Tone, &str)> {
        let notes = report.parts.iter().filter_map(|part| match part {
            Part::Note(note) => Some((note.tone, note.text.as_str())),
            _ => None,
        });
        notes.collect()
    }

    fn table(report: &Report) -> &Table {
        let table = report.parts.iter().find_map(|part| match part {
            Part::Table(table) => Some(table),
            _ => None,
        });
        table.unwrap()
    }

    fn rows(report: &Report) -> Vec<Vec<&str>> {
        let rows = table(report).rows.iter();
        rows.map(|row| row.iter().map(|cell| cell.text.as_str()).collect())
            .collect()
    }

    /// The values are the output of the class `URL` in Node.js.
    #[test]
    fn a_url_has_parts() {
        let report = read(
            "https://user:p%40ss@例え.テスト:8443/道/a%2Fb?q=a+b%26c&utm_source=x&q=%E5%80%A4&empty=&flag#節 1",
        )
        .unwrap();
        assert_eq!(report.fact("Scheme"), Some("https"));
        assert_eq!(report.fact("User"), Some("user"));
        assert_eq!(report.fact("Password"), Some("p@ss"));
        assert_eq!(report.fact("Host"), Some("例え.テスト"));
        assert_eq!(report.fact("ASCII host"), Some("xn--r8jz45g.xn--zckzah"));
        assert_eq!(report.fact("Port"), Some("8443"));
        assert_eq!(report.fact("Path"), Some("/道/a/b"));
        assert_eq!(report.fact("Fragment"), Some("節 1"));
        assert_eq!(
            rows(&report),
            [
                ["q", "a b&c", ""],
                ["utm_source", "x", "Tracking"],
                ["q", "値", ""],
                ["empty", "", ""],
                ["flag", "", ""],
            ]
        );
        assert_eq!(
            report.first_text(),
            "https://user:p%40ss@xn--r8jz45g.xn--zckzah:8443/%E9%81%93/a%2Fb?q=a+b%26c&q=%E5%80%A4&empty=&flag#%E7%AF%80%201"
        );
        let notes = notes(&report);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0], (Tone::Caution, "The URL contains a password."));
    }

    #[test]
    fn a_password_is_hidden() {
        let report = read("https://user:hunter2@example.com/").unwrap();
        let fact = report.parts.iter().find_map(|part| match part {
            Part::Facts(facts) => facts.facts.iter().find(|fact| fact.name == "Password"),
            _ => None,
        });
        assert!(fact.unwrap().is_secret);
        assert!(!format!("{report:?}").contains("hunter2"));
        let source = "https://user:hunter2@example.com/?gclid=1";
        for source in [source.to_owned(), format!("{source}\nhttps://example.com/")] {
            let report = read(&source).unwrap();
            assert!(report.first_text().contains("hunter2"));
            let is_secret = |part: &Part| matches!(part, Part::Text(text) if text.is_secret);
            assert!(report.parts.iter().any(is_secret));
        }
    }

    #[test]
    fn a_simple_url_has_few_parts() {
        let report = read("https://example.com").unwrap();
        assert_eq!(report.fact("Port"), Some("443"));
        assert_eq!(report.fact("Path"), Some("/"));
        assert_eq!(report.fact("ASCII host"), None);
        assert_eq!(report.fact("User"), None);
        assert_eq!(report.parts.len(), 1);
        let report = read("https://example.com/?fbclid=1").unwrap();
        assert_eq!(report.first_text(), "https://example.com/");
        let report = read("mailto:info@example.com?subject=a%20b").unwrap();
        assert_eq!(report.fact("Path"), Some("info@example.com"));
        assert_eq!(rows(&report), [["subject", "a b"]]);
    }

    #[test]
    fn a_host_without_a_scheme_gets_https() {
        for source in [
            "example.com/a",
            "example.com:8080/a",
            "//example.com/a",
            "localhost:3000",
        ] {
            let report = read(source).unwrap();
            assert_eq!(report.fact("Scheme"), Some("https"), "{source}");
            assert!(notes(&report)[0].1.contains("no scheme"), "{source}");
        }
        let problem = read("no url").unwrap_err();
        assert_eq!(problem.place, Some(0..6));
        assert!(read("https://").is_err());
        assert!(read("https://exa mple.com/").is_err());
    }

    #[test]
    fn a_host_with_mixed_scripts_is_suspicious() {
        let caution = |source: &str| {
            let report = read(source).unwrap();
            notes(&report)
                .iter()
                .any(|(tone, _)| *tone == Tone::Caution)
        };
        // The first two letters are Cyrillic.
        assert!(caution("https://раypal.example/"));
        assert!(caution("https://xn--ypal-43d9g.example/"));
        // All letters are Cyrillic, and all of them look like Latin ones.
        assert!(caution("https://аррӏе.example/"));
        for source in [
            "https://пример.example/",
            "https://例えばABC.example/",
            "https://日本語テスト.example/",
            "https://한국어abc.example/",
            "https://münchen.example/",
            "https://192.0.2.1/",
            "https://[2001:db8::1]/",
        ] {
            assert!(!caution(source), "{source}");
        }
        // The user sees another host before the sign @.
        assert!(caution("https://example.com@192.0.2.1/"));
    }

    #[test]
    fn several_urls_have_a_table() {
        let report =
            read("https://example.com/a?utm_medium=b&c=1\n\nnothing\r\nexample.org\n").unwrap();
        let rows = rows(&report);
        assert_eq!(
            rows[0],
            ["1", "https", "example.com", "/a", "2", "Tracking"]
        );
        assert_eq!(rows[1][0], "3");
        assert_eq!(rows[1][5], "Not a URL");
        assert_eq!(rows[2], ["4", "https", "example.org", "/", "0", ""]);
        assert_eq!(
            report.first_text(),
            "https://example.com/a?c=1\n\nnothing\nhttps://example.org/"
        );
        assert_eq!(
            notes(&report)[0],
            (Tone::Caution, "1 of 3 lines is not a URL.")
        );
        assert!(read("a\nb").is_err());
    }

    fn encode(part: &'static str, source: &str) -> String {
        let input = Input::new("encode")
            .with("source", source)
            .with_choice("part", part);
        testing::run(&Url, input).unwrap().first_text().to_owned()
    }

    #[test]
    fn each_part_of_a_url_has_its_own_characters() {
        // The first two values are the output of `urllib.parse.quote` in Python 3.15, and
        // the third one is the output of `URLSearchParams` in Node.js.
        let text = "a b/値?&=+~*'";
        assert_eq!(
            encode("query", text),
            "a%20b%2F%E5%80%A4%3F%26%3D%2B~%2A%27"
        );
        assert_eq!(encode("path", text), "a%20b%2F%E5%80%A4%3F&=+~*'");
        assert_eq!(
            encode("form", "a b*-._~値+&\n"),
            "a+b*-._%7E%E5%80%A4%2B%26%0A"
        );
        assert_eq!(encode("query", "%20"), "%2520");
        assert_eq!(encode("form", "%20"), "%2520");
    }

    #[test]
    fn a_complete_url_stays_a_url() {
        assert_eq!(
            encode("url", "https://例え.テスト:80/道 1?q=あ&r=a|b%20c%#[x]"),
            "https://xn--r8jz45g.xn--zckzah:80/%E9%81%93%201?q=%E3%81%82&r=a%7Cb%20c%25#[x]"
        );
        assert_eq!(encode("url", "/道?a=b"), "/%E9%81%93?a=b");
        assert_eq!(
            encode("url", "https://ü@example.com"),
            "https://%C3%BC@example.com"
        );
    }

    #[test]
    fn each_line_can_be_a_value() {
        let input = Input::new("encode")
            .with("source", "a b\r\n値\n")
            .with("per_line", true);
        let report = testing::run(&Url, input).unwrap();
        assert_eq!(report.first_text(), "a%20b\n%E5%80%A4");
        assert_eq!(encode("query", "a\nb"), "a%0Ab");
    }

    fn decode(source: &str) -> Result<Report, Problem> {
        testing::run(&Url, Input::new("decode").with("source", source))
    }

    #[test]
    fn an_encoded_text_becomes_readable() {
        let report = decode("a+b%20%E5%80%A4").unwrap();
        assert_eq!(report.first_text(), "a+b 値");
        assert_eq!(report.parts.len(), 1);
        let input = Input::new("decode")
            .with("source", "a+b")
            .with("plus_is_space", true);
        assert_eq!(testing::run(&Url, input).unwrap().first_text(), "a b");
    }

    #[test]
    fn a_text_with_two_encodings_has_both_results() {
        // The value is the output of two calls of `urllib.parse.quote`.
        let report = decode("%25E5%2580%25A4%25201").unwrap();
        assert_eq!(report.first_text(), "%E5%80%A4%201");
        assert!(notes(&report)[0].1.contains("twice"));
        let Some(Part::Text(text)) = report.parts.last() else {
            panic!("{report:?}");
        };
        assert_eq!(text.content, "値 1");
    }

    #[test]
    fn a_wrong_escape_has_a_position() {
        let report = decode("a\n100% %41").unwrap();
        assert_eq!(report.first_text(), "a\n100% A");
        let notes = notes(&report);
        assert_eq!(notes[0].0, Tone::Caution);
        assert!(notes[0].1.contains("line 2, column 4"), "{}", notes[0].1);
        // The bytes are 値 in Shift_JIS.
        let problem = decode("a%41%92%6C").unwrap_err();
        assert_eq!(problem.place, Some(4..7));
    }

    fn recognized(text: &str) -> Option<(&'static str, Confidence, String)> {
        let found = Url.recognize(Clip::Text(text))?;
        assert_eq!(found.input.text("source"), text);
        Some((found.input.mode(), found.confidence, found.description))
    }

    #[test]
    fn the_start_page_knows_urls_and_escapes() {
        assert_eq!(
            recognized("https://user:secret@example.com/%E3%81%82%E3%81%84"),
            Some(("read", Confidence::Likely, "URL, example.com".to_owned()))
        );
        assert_eq!(
            recognized("%E3%81%82"),
            Some((
                "decode",
                Confidence::Likely,
                "Text with URL escapes".to_owned()
            ))
        );
        for text in [
            "100%25",
            "https://",
            "https://example.com a",
            "a://",
            "50% %",
            "http",
            // The texts are formats of `printf`.
            "%02d:%02d:%02d",
            "user_%04d_%04d.png",
            "%08x%08x",
            "%E3%81%82%7F",
        ] {
            assert_eq!(recognized(text), None, "{text}");
        }
        // A form of a browser writes both characters for the end of a line.
        assert!(recognized("a%0D%0Ab%09c").is_some());
        let long = "a".repeat(1_000_000);
        assert_eq!(recognized(&long), None);
        // Each start moves the end of the examined part inside an escape or a character.
        let long = "%E3%81%82".repeat(10_000);
        for start in ["", "a", "ab", "abc", "abcdef"] {
            assert!(recognized(&format!("{start}{long}")).is_some(), "{start}");
        }
        assert_eq!(recognized(&format!("%01{long}")), None);
    }
}
