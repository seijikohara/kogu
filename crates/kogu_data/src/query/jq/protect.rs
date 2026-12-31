//! Puts the filters of the module `guard` into a filter.
//!
//! The condition of `if` does not change the current value and its path. A filter with
//! `if step then … else . end` has the same results as without it, also in `path` and on
//! the left side of an assignment.

use jaq_core::{
    load::{
        lex::StrPart,
        parse::{BinaryOp, Def, Pattern, Term},
    },
    ops::Math,
    path::{Part, Path},
};

use super::guard::{MULTIPLY, SIZE, STEP};

/// The variable with the right side of an assignment.
const RIGHT: &str = "$kogu right";

/// The native filters that change a complete value into a text.
const WRITERS: &[&str] = &["tojson"];

/// The native filter with a result for each number between two numbers.
const RANGE: &str = "range";

/// Protects the body of a definition. Each call counts as a step.
pub fn definition(definition: Def<&str>) -> Def<&str> {
    Def {
        body: guarded(STEP, term(definition.body)),
        ..definition
    }
}

/// Returns a filter that runs only after a check of its input.
fn guarded<'s>(check: &'s str, body: Term<&'s str>) -> Term<&'s str> {
    let check = Term::Call(check, Vec::new());
    Term::IfThenElse(vec![(check, body)], None)
}

/// Returns a filter that checks each of its results.
fn checked<'s>(body: Term<&'s str>, check: &'s str) -> Term<&'s str> {
    pipe(body, None, guarded(check, Term::Id))
}

fn pipe<'s>(
    left: Term<&'s str>,
    pattern: Option<Pattern<&'s str>>,
    right: Term<&'s str>,
) -> Term<&'s str> {
    Term::BinOp(Box::new(left), BinaryOp::Pipe(pattern), Box::new(right))
}

#[expect(clippy::boxed_local, reason = "the parts of a term are in boxes")]
fn boxed(filter: Box<Term<&str>>) -> Box<Term<&str>> {
    Box::new(term(*filter))
}

/// Protects a filter.
pub fn term(filter: Term<&str>) -> Term<&str> {
    match filter {
        Term::Id | Term::Num(_) | Term::Break(_) | Term::Var(_) | Term::Arr(None) => filter,
        Term::Recurse => checked(filter, STEP),
        Term::Str(format, parts) => text(format, parts),
        Term::Arr(Some(items)) => Term::Arr(Some(boxed(items))),
        Term::Obj(members) => Term::Obj(
            members
                .into_iter()
                .map(|(key, value)| (key_term(key), value.map(term)))
                .collect(),
        ),
        Term::Neg(value) => Term::Neg(boxed(value)),
        Term::BinOp(left, operator, right) => binary(term(*left), operator, term(*right)),
        Term::Label(name, body) => Term::Label(name, boxed(body)),
        Term::Fold(name, values, pattern_, mut steps) => {
            // The second part runs for each value with the previous result.
            for (index, step) in steps.iter_mut().enumerate() {
                let body = term(std::mem::take(step));
                *step = if index == 1 {
                    guarded(STEP, body)
                } else {
                    body
                };
            }
            Term::Fold(name, boxed(values), pattern(pattern_), steps)
        }
        Term::TryCatch(body, catch) => Term::TryCatch(boxed(body), catch.map(boxed)),
        Term::IfThenElse(branches, last) => Term::IfThenElse(
            branches
                .into_iter()
                .map(|(condition, body)| (term(condition), term(body)))
                .collect(),
            last.map(boxed),
        ),
        Term::Def(definitions, body) => Term::Def(
            definitions.into_iter().map(definition).collect(),
            boxed(body),
        ),
        Term::Call(name, arguments) => {
            let arguments: Vec<_> = arguments.into_iter().map(term).collect();
            let count = arguments.len();
            let call = Term::Call(name, arguments);
            if name == RANGE && count == 3 {
                checked(call, STEP)
            } else if WRITERS.contains(&name) && count == 0 {
                guarded(SIZE, call)
            } else {
                call
            }
        }
        Term::Path(start, path) => {
            let has_many = path
                .0
                .iter()
                .any(|(part, _)| matches!(part, Part::Range(None, None)));
            let parts = path.0.into_iter().map(|(part, optional)| {
                let part = match part {
                    Part::Index(index) => Part::Index(term(index)),
                    Part::Range(from, to) => Part::Range(from.map(term), to.map(term)),
                };
                (part, optional)
            });
            let path = Term::Path(boxed(start), Path(parts.collect()));
            if has_many { checked(path, STEP) } else { path }
        }
    }
}

/// Protects the key of an object. The library needs the form of a short key, such as
/// `{$name}` or `{"a"}`, so a key without a filter inside stays.
fn key_term(key: Term<&str>) -> Term<&str> {
    match key {
        Term::Str(format, parts) => Term::Str(format, parts_of(parts)),
        key => term(key),
    }
}

/// The parts of a text in quotes.
type Parts<'s> = Vec<StrPart<&'s str, Term<&'s str>>>;

fn parts_of(parts: Parts<'_>) -> Parts<'_> {
    parts
        .into_iter()
        .map(|part| match part {
            StrPart::Term(value) => StrPart::Term(checked(term(value), SIZE)),
            part => part,
        })
        .collect()
}

fn text<'s>(format: Option<&'s str>, parts: Vec<StrPart<&'s str, Term<&'s str>>>) -> Term<&'s str> {
    let has_terms = parts.iter().any(|part| matches!(part, StrPart::Term(_)));
    let text = Term::Str(format, parts_of(parts));
    if has_terms { checked(text, STEP) } else { text }
}

fn binary<'s>(
    left: Term<&'s str>,
    operator: BinaryOp<&'s str>,
    right: Term<&'s str>,
) -> Term<&'s str> {
    let calculate = |operator, left, right| match operator {
        Math::Mul => Term::Call(MULTIPLY, vec![left, right]),
        _ => checked(
            Term::BinOp(Box::new(left), BinaryOp::Math(operator), Box::new(right)),
            STEP,
        ),
    };
    match operator {
        BinaryOp::Pipe(names) => pipe(left, names.map(pattern), right),
        BinaryOp::Math(operator @ (Math::Add | Math::Mul)) => calculate(operator, left, right),
        // The manual of jq defines `a += b` as `b as $x | a |= . + $x`.
        BinaryOp::UpdateMath(operator @ (Math::Add | Math::Mul)) => {
            let change = calculate(operator, Term::Id, Term::Var(RIGHT));
            let update = Term::BinOp(Box::new(left), BinaryOp::Update, Box::new(change));
            pipe(right, Some(Pattern::Var(RIGHT)), update)
        }
        operator => Term::BinOp(Box::new(left), operator, Box::new(right)),
    }
}

fn pattern(names: Pattern<&str>) -> Pattern<&str> {
    match names {
        Pattern::Var(_) => names,
        Pattern::Arr(items) => Pattern::Arr(items.into_iter().map(pattern).collect()),
        Pattern::Obj(members) => Pattern::Obj(
            members
                .into_iter()
                .map(|(key, value)| (key_term(key), pattern(value)))
                .collect(),
        ),
    }
}
