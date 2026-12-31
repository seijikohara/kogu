//! Creates a JSON Schema from a value, and checks a value against a JSON Schema.

use jsonschema::error::ValidationErrorKind;
use jsonschema::paths::{Location, LocationSegment};
use kogu_tool::{Control, Problem};

use crate::{
    json,
    shape::{Form, Object, Shape},
    value::{Kind, Member, Node, Path, Step},
};

/// The version of JSON Schema for a new schema.
const VERSION: &str = "https://json-schema.org/draft/2020-12/schema";

/// The highest number of violations with a place. A longer list does not help the user.
pub const MAX_VIOLATIONS: usize = 10_000;

/// Creates a schema that a value with the shape matches.
pub fn create(shape: &Shape) -> Node {
    let mut members = vec![Member::new("$schema", Kind::text(VERSION))];
    members.append(&mut keywords(shape));
    Kind::Map(members).into()
}

/// Returns the keywords for a shape. A keyword such as `properties` has an effect only for
/// the values of its type, so a place with several types needs only one schema.
fn keywords(shape: &Shape) -> Vec<Member> {
    let has_number = shape.has_fraction;
    let types = [
        ("object", shape.object.is_some()),
        ("array", shape.items.is_some()),
        ("string", shape.text.is_some()),
        ("integer", shape.whole.is_some() && !has_number),
        ("number", has_number),
        ("boolean", shape.has_boolean),
        ("null", shape.has_null),
    ];
    let mut types: Vec<Node> = types
        .into_iter()
        .filter(|(_, is_present)| *is_present)
        .map(|(name, _)| Kind::text(name).into())
        .collect();
    let mut members = Vec::new();
    match types.len() {
        0 => {}
        1 => members.push(Member::new("type", types.remove(0).kind)),
        _ => members.push(Member::new("type", Kind::List(types))),
    }
    let format = match shape.text {
        Some(Form::DateTime) => Some("date-time"),
        Some(Form::Date) => Some("date"),
        Some(Form::Uuid) => Some("uuid"),
        Some(Form::Email) => Some("email"),
        Some(Form::Uri) => Some("uri"),
        Some(Form::Other) | None => None,
    };
    if let Some(format) = format {
        members.push(Member::new("format", Kind::text(format)));
    }
    if let Some(object) = &shape.object {
        members.append(&mut object_keywords(object));
    }
    if let Some(items) = &shape.items {
        let items = keywords(items);
        if !items.is_empty() {
            members.push(Member::new("items", Kind::Map(items)));
        }
    }
    members
}

fn object_keywords(object: &Object) -> Vec<Member> {
    let mut members = Vec::new();
    if object.fields.is_empty() {
        return members;
    }
    let properties = object.fields.iter();
    let properties =
        properties.map(|field| Member::new(field.key.clone(), Kind::Map(keywords(&field.shape))));
    members.push(Member::new("properties", Kind::Map(properties.collect())));
    let required = object.fields.iter();
    let required: Vec<Node> = required
        .filter(|field| !object.is_optional(field))
        .map(|field| Kind::text(field.key.clone()).into())
        .collect();
    if !required.is_empty() {
        members.push(Member::new("required", Kind::List(required)));
    }
    members
}

/// A value that does not match a schema.
#[derive(Debug, PartialEq, Eq)]
pub struct Violation {
    /// The place as a JSONPath.
    pub location: String,
    /// The first byte of the value in the source.
    pub start: usize,
    /// The start of the value.
    pub value: String,
    /// The rule that the value does not follow.
    pub reason: String,
}

/// The values that do not match a schema.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Violations {
    /// The first violations up to [`MAX_VIOLATIONS`].
    pub items: Vec<Violation>,
    /// Whether more violations exist.
    pub has_more: bool,
}

/// Checks a value. The function never reads a schema from another file or address.
///
/// # Errors
///
/// Returns a problem in the schema if the schema is wrong.
pub fn check(root: &Node, schema: &Node, control: &Control) -> Result<Violations, Problem> {
    let validator = jsonschema::options()
        .offline()
        .should_validate_formats(true)
        .build(&json::to_value(schema, control)?)
        .map_err(|error| schema_problem(&error, schema))?;
    let value = json::to_value(root, control)?;
    let mut violations = Violations::default();
    for error in validator.iter_errors(&value) {
        control.check()?;
        if violations.items.len() == MAX_VIOLATIONS {
            violations.has_more = true;
            break;
        }
        let (location, node) = find(root, error.instance_path());
        violations.items.push(Violation {
            location,
            start: node.span.start,
            value: json::preview(node),
            reason: error.masked_with("The value").to_string(),
        });
    }
    Ok(violations)
}

/// Returns the JSONPath and the value for a location of the library.
fn find<'a>(root: &'a Node, location: &Location) -> (String, &'a Node) {
    let mut node = root;
    let mut steps = Vec::new();
    for segment in location {
        let next = match (&segment, &node.kind) {
            (LocationSegment::Property(key), Kind::Map(members)) => members
                .iter()
                .find(|member| member.key == *key)
                .map(|member| (Step::Key(&member.key), &member.value)),
            (LocationSegment::Index(index), Kind::List(items)) => {
                items.get(*index).map(|item| (Step::Index(*index), item))
            }
            _ => None,
        };
        let Some((step, value)) = next else {
            break;
        };
        steps.push(step);
        node = value;
    }
    (Path(&steps).to_string(), node)
}

fn schema_problem(error: &jsonschema::ValidationError, schema: &Node) -> Problem {
    if let ValidationErrorKind::Referencing(reference) = error.kind() {
        return match reference {
            jsonschema::ReferencingError::Unretrievable { uri, .. } => Problem::new(format!(
                "The schema needs {uri}, and Kogu does not read other files or addresses."
            ))
            .hint("Copy the other schema into $defs, and refer to #/$defs/…"),
            other => Problem::new(format!("The schema has a wrong reference: {other}."))
                .hint("Check the values of $ref."),
        };
    }
    let (location, node) = find(schema, error.instance_path());
    let reason = error.masked_with("the value").to_string();
    Problem::new(format!("The schema is wrong at {location}: {reason}."))
        .hint("Check the value of the keyword.")
        .at(node.span.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::Style;

    fn read(source: &str) -> Node {
        json::read(source, &Control::default()).unwrap().root
    }

    fn created(source: &str) -> String {
        let shape = Shape::of(&[read(source)], false, &Control::default()).unwrap();
        let text = json::write(&create(&shape), Style::Compact).text;
        let start = format!("{{\"$schema\":\"{VERSION}\"");
        text.strip_prefix(&start).unwrap().to_owned()
    }

    fn checked(source: &str, schema: &str) -> Vec<(String, String)> {
        let result = check(&read(source), &read(schema), &Control::default()).unwrap();
        let items = result.items.into_iter();
        items.map(|item| (item.location, item.reason)).collect()
    }

    #[test]
    fn a_schema_has_the_types_of_the_value() {
        for (source, expected) in [
            ("1", r#","type":"integer"}"#),
            ("[1,2.5]", r#","type":"array","items":{"type":"number"}}"#),
            ("[]", r#","type":"array"}"#),
            ("{}", r#","type":"object"}"#),
            (
                r#"[null,"a",true]"#,
                r#","type":"array","items":{"type":["string","boolean","null"]}}"#,
            ),
            (
                r#"[{"a":"2026-12-31","b":1},{"a":"2026-01-01"}]"#,
                r#","type":"array","items":{"type":"object","properties":{"a":{"type":"string","format":"date"},"b":{"type":"integer"}},"required":["a"]}}"#,
            ),
        ] {
            assert_eq!(created(source), expected, "{source}");
        }
    }

    #[test]
    fn a_value_matches_its_own_schema() {
        let source = r#"{"id":"123e4567-e89b-12d3-a456-426614174000","n":[1,2.5,null,{}],
            "mail":"aiko@example.com","at":"2026-12-31T09:30:00+09:00","day":"2026-12-31",
            "url":["https://example.com/a?b=c","ftp://example.com:21/x"],"big":1e400,
            "items":[{"a":1},{"a":"x","b":[[]]}],"huge":123456789012345678901234567890}"#;
        let control = Control::default();
        let root = read(source);
        let shape = Shape::of(std::slice::from_ref(&root), false, &control).unwrap();
        let result = check(&root, &create(&shape), &control).unwrap();
        assert_eq!(result, Violations::default());
    }

    #[test]
    fn each_violation_has_a_place_and_a_reason() {
        let schema = r#"{"type":"object","required":["id"],"properties":{
            "name":{"type":"string","minLength":2},"mail":{"format":"email"},
            "n":{"items":{"maximum":2}}}}"#;
        let source = r#"{"name":"a","mail":"x","n":[1,3]}"#;
        let mut violations = checked(source, schema);
        violations.sort();
        let places: Vec<_> = violations.iter().map(|(place, _)| place.as_str()).collect();
        assert_eq!(places, ["$", "$.mail", "$.n[1]", "$.name"]);
        assert_eq!(violations[0].1, "\"id\" is a required property");
        assert_eq!(
            violations[2].1,
            "The value is greater than the maximum of 2"
        );
        assert_eq!(checked("{\"id\":1}", schema), []);
    }

    #[test]
    fn a_wrong_schema_is_a_problem() {
        let control = Control::default();
        let schema = read(r#"{"properties":{"a":{"type":"text"}}}"#);
        let problem = check(&read("1"), &schema, &control).unwrap_err();
        assert!(
            problem.message.contains("$.properties.a.type"),
            "{problem:?}"
        );
        assert_eq!(problem.place, Some(27..33));
        for reference in [
            "https://example.com/a.json",
            "file:///etc/hosts",
            "other.json",
        ] {
            let schema = read(&format!("{{\"$ref\":\"{reference}\"}}"));
            let problem = check(&read("1"), &schema, &control).unwrap_err();
            assert!(problem.message.contains("does not read"), "{problem:?}");
        }
        let schema = read("{\"$ref\":\"#/$defs/a\"}");
        let problem = check(&read("1"), &schema, &control).unwrap_err();
        assert!(problem.message.contains("wrong reference"), "{problem:?}");
        // A reference to itself has no rule.
        for schema in [r##"{"$ref":"#"}"##, r##"{"allOf":[{"$ref":"#"}]}"##] {
            assert_eq!(checked("[1]", schema), []);
        }
    }

    #[test]
    fn an_earlier_version_of_json_schema_has_its_own_rules() {
        // In draft 4, `exclusiveMaximum` is a truth value.
        let schema = r#"{"$schema":"http://json-schema.org/draft-04/schema#",
            "maximum":2,"exclusiveMaximum":true}"#;
        assert_eq!(checked("2", schema).len(), 1);
        assert_eq!(checked("1", schema), []);
    }
}
