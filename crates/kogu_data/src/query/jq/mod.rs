//! The language of jq, <https://jqlang.org/manual/>, with the library jaq.
//!
//! The filters `env`, `halt`, `halt_error`, `debug`, `stderr`, `input`, `inputs`, `import`,
//! and `include` are not available. A filter can use only the content.

mod convert;
mod guard;
mod protect;

use std::ops::Range;

use jaq_core::{
    Compiler, Ctx, Vars, compile,
    load::{self, Arena, File, Loader, lex, parse},
};
use jaq_json::Val;
use kogu_tool::{Control, Problem, format as texts};

use self::{
    convert::{to_node, to_value},
    guard::{Data, Guard, Guarded},
};
use super::problem;
use crate::value::Node;

/// The highest number of results. The window shows more only slowly.
const MAX_RESULTS: usize = 100_000;

/// The filters that act outside of the content. `env` reads secrets, and `halt` stops
/// the program.
const REMOVED: &[&str] = &[
    "env",
    "halt",
    "halt_error",
    "debug",
    "debug_empty",
    "stderr",
    "stderr_empty",
];

/// The native filters that the module `guard` replaces.
const REPLACED: &[&str] = &["fromjson"];

/// The definitions after those of the library.
const LIBRARY: &str = include_str!("library.jq");

/// The name of the definition with the filter of the user.
const MAIN: &str = "kogu_main";

/// The highest number of characters of an error with a value.
const MAX_ERROR: usize = 200;

/// The results of a filter.
#[derive(Debug)]
pub struct Results {
    /// The values.
    pub nodes: Vec<Node>,
    /// Whether the filter has more values than the limit.
    pub has_more: bool,
}

/// Runs a filter on a value.
///
/// # Errors
///
/// Returns a problem with a place in the query for a wrong filter. A problem without a place
/// is an error of the running filter, or the filter needs too much time or memory.
pub fn run(root: &Node, query: &str, control: &Control) -> Result<Results, Problem> {
    run_with(root, query, control, guard::MAX_STEPS)
}

fn run_with(
    root: &Node,
    query: &str,
    control: &Control,
    max_steps: usize,
) -> Result<Results, Problem> {
    let filter = compile(query)?;
    let guard = Guard::new(control, max_steps);
    let data = Data {
        table: &filter.lut,
        guard: &guard,
    };
    let context = Ctx::<Guarded>::new(data, Vars::new([]));
    let mut results = Results {
        nodes: Vec::new(),
        has_more: false,
    };
    for result in filter.id.run((context, to_value(root))) {
        let value = result.map_err(|exception| {
            guard
                .problem()
                .unwrap_or_else(|| match exception.get_err() {
                    Ok(error) => failure(&error.into_val()),
                    Err(_) => problem("The filter stopped without a result."),
                })
        })?;
        control.check()?;
        if results.nodes.len() == MAX_RESULTS {
            results.has_more = true;
            break;
        }
        if !guard.is_small(&value) {
            return Err(guard
                .problem()
                .unwrap_or_else(|| problem("The result is too large.")));
        }
        results.nodes.push(to_node(&value, 0)?);
    }
    Ok(results)
}

/// Creates a problem from the value of an error.
fn failure(value: &Val) -> Problem {
    let text = match value {
        Val::TStr(bytes) => String::from_utf8_lossy(bytes).into_owned(),
        value => value.to_string(),
    };
    let mut text = text.trim().trim_end_matches('.').to_owned();
    if let Some((end, _)) = text.char_indices().nth(MAX_ERROR) {
        text.truncate(end);
        text.push('\u{2026}');
    }
    problem(format!("The filter failed: {text}."))
        .hint("Add ? after a path to skip the values without it.")
}

fn compile<'q>(query: &'q str) -> Result<jaq_core::Filter<Guarded>, Problem> {
    let tokens = lex::Lexer::new(query)
        .lex()
        .map_err(|errors| lex_problem(query, errors.first()))?;
    let term = parse::Parser::new(&tokens)
        .parse(|parser| parser.term())
        .map_err(|errors| {
            let (expected, found) = match errors.first() {
                Some((expected, found)) => (expected.as_str(), *found),
                None => ("a filter", None),
            };
            let place = place(query, lex::Token::opt_as_str(found, query)).unwrap_or_default();
            if found.is_none() {
                return problem(format!(
                    "The filter ends before {}.",
                    with_article(expected)
                ))
                .hint("Complete the filter.")
                .at(place);
            }
            if expected == "nothing" {
                return problem("The filter has a part that jq does not expect here.")
                    .hint("Add an operator such as | before the mark, or remove the part.")
                    .at(place);
            }
            problem(format!("The filter needs {} here.", with_article(expected)))
                .hint("Check the filter at the mark.")
                .at(place)
        })?;
    let main = parse::Def {
        name: MAIN,
        args: Vec::new(),
        body: term,
    };
    let mut definitions: Vec<parse::Def<&'q str>> = Vec::new();
    let own = load::parse(LIBRARY, |parser| parser.defs()).unwrap_or_default();
    for definition in jaq_core::defs()
        .chain(jaq_std::defs())
        .chain(jaq_json::defs())
        .chain(own)
    {
        if !REMOVED.contains(&definition.name) {
            definitions.push(protect::definition(definition));
        }
    }
    definitions.push(protect::definition(main));
    let natives = jaq_core::funs()
        .chain(jaq_std::funs())
        .chain(jaq_json::funs())
        .filter(|(name, ..)| !REMOVED.contains(name) && !REPLACED.contains(name))
        .chain(guard::filters());
    let arena = Arena::default();
    let program = File {
        code: MAIN,
        path: (),
    };
    let modules = Loader::new(definitions)
        .load(&arena, program)
        .map_err(|_| problem("Kogu cannot read the filter."))?;
    Compiler::default()
        .with_funs(natives)
        .compile(modules)
        .map_err(|errors| {
            let first = errors.into_iter().flat_map(|(_, errors)| errors).next();
            first.map_or_else(
                || problem("Kogu cannot read the filter."),
                |(name, kind)| undefined(query, name, &kind),
            )
        })
}

/// Returns the words of the library with an article. A keyword has none.
fn with_article(expected: &str) -> String {
    let is_keyword = matches!(expected, "as" | "then" | "else or end" | "end");
    match expected.chars().next() {
        Some('a' | 'e' | 'i' | 'o') if !is_keyword => format!("an {expected}"),
        Some('a'..='z') if !is_keyword => format!("a {expected}"),
        _ => expected.to_owned(),
    }
}

fn lex_problem(query: &str, error: Option<&lex::Error<&str>>) -> Problem {
    let Some((expected, rest)) = error else {
        return problem("Kogu cannot read the filter.");
    };
    let start = place(query, rest).unwrap_or_default().start;
    let end = start + rest.chars().next().map_or(0, char::len_utf8);
    match expected {
        lex::Expect::Token => problem("The filter has a sign that jq does not know."),
        expected => problem(format!(
            "The filter needs {} here.",
            with_article(expected.as_str())
        )),
    }
    .hint("Check the filter at the mark.")
    .at(start..end)
}

fn undefined(query: &str, name: &str, kind: &compile::Undefined) -> Problem {
    let text = match kind {
        compile::Undefined::Filter(0) => format!("jq has no filter {name}."),
        compile::Undefined::Filter(count) => {
            format!(
                "jq has no filter {name} with {}.",
                texts::count(*count, "argument")
            )
        }
        kind => format!("The filter has no {} {name}.", kind.as_str()),
    };
    let hint = if REMOVED.contains(&name) || matches!(name, "input" | "inputs" | "$ENV") {
        "In Kogu, a filter can use only the content."
    } else {
        "Check the name and the number of arguments."
    };
    let problem = problem(text).hint(hint);
    match place(query, name) {
        Some(place) => problem.at(place),
        None => problem,
    }
}

/// Returns the place of a part of the query, or `None` for a name of the library.
fn place(query: &str, part: &str) -> Option<Range<usize>> {
    let start = part.as_ptr().addr().checked_sub(query.as_ptr().addr())?;
    let end = start.checked_add(part.len())?;
    (query.get(start..end)? == part).then_some(start..end)
}

#[cfg(test)]
mod tests;
