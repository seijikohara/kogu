//! The values that stay after a change of the mode.
//!
//! Two modes can have a field with the same identifier and another default. Only a value
//! that the user changed goes to the next mode. All other fields get the default of the
//! next mode.

use std::collections::{BTreeMap, BTreeSet};

use kogu_tool::{Field, Input, Kind, Value};

/// Remembers which choices, switches, and numbers the user changed.
#[derive(Default)]
pub(super) struct Defaults {
    /// The present values, and whether the user selected them.
    known: BTreeMap<&'static str, (Value, bool)>,
    /// The fields whose values belong to the default of an earlier mode.
    outdated: BTreeSet<&'static str>,
}

impl Defaults {
    /// Prepares for the fields of another mode.
    pub fn change_mode(&mut self) {
        let unchanged = self.known.iter().filter(|(_, (_, is_own))| !is_own);
        self.outdated.extend(unchanged.map(|(id, _)| *id));
        self.known.retain(|_, (_, is_own)| *is_own);
    }

    /// Replaces the defaults of an earlier mode with the defaults of the fields.
    pub fn renew(&mut self, fields: &[Field], input: &mut Input) {
        for field in fields {
            if let Some(default) = default_of(field)
                && self.outdated.remove(field.id)
            {
                input.set(field.id, default);
            }
        }
    }

    /// Remembers the values of the fields.
    pub fn remember(&mut self, fields: &[Field], input: &Input) {
        for field in fields {
            let (Some(default), Some(value)) = (default_of(field), input.value(field.id)) else {
                continue;
            };
            // A value from an earlier mode can be equal to the default of the present one.
            // It is still the value of the user.
            let is_same = self
                .known
                .get(field.id)
                .is_some_and(|(known, _)| known == value);
            if !is_same {
                let is_own = *value != default;
                self.known.insert(field.id, (value.clone(), is_own));
            }
        }
    }
}

fn default_of(field: &Field) -> Option<Value> {
    match field.kind {
        Kind::Choice { default, .. } => Some(Value::Choice(default)),
        Kind::Switch { default } => Some(Value::Switch(default)),
        Kind::Number { default, .. } => Some(Value::Number(default)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use kogu_tool::Choice;

    use super::*;

    const ENCODE: &[Choice] = &[
        Choice::new("standard", "Standard"),
        Choice::new("url", "URL"),
    ];
    const DECODE: &[Choice] = &[
        Choice::new("detect", "Detect"),
        Choice::new("standard", "Standard"),
        Choice::new("url", "URL"),
    ];

    fn fields(mode: &str) -> Vec<Field> {
        let (choices, width) = if mode == "encode" {
            (ENCODE, 76)
        } else {
            (DECODE, 0)
        };
        vec![
            Field::choice("alphabet", "Alphabet", choices),
            Field::number("width", "Width", width, 0, 100),
        ]
    }

    /// Changes the values as the page does.
    fn show(defaults: &mut Defaults, input: &mut Input) {
        let fields = fields(input.mode());
        defaults.renew(&fields, input);
        input.complete(&fields);
        defaults.remember(&fields, input);
    }

    fn change_mode(defaults: &mut Defaults, input: &mut Input, mode: &'static str) {
        defaults.change_mode();
        input.set_mode(mode);
        show(defaults, input);
    }

    #[test]
    fn an_unchanged_field_gets_the_default_of_the_next_mode() {
        let (mut defaults, mut input) = (Defaults::default(), Input::new("encode"));
        show(&mut defaults, &mut input);
        input.set("width", Value::Number(20));
        show(&mut defaults, &mut input);
        change_mode(&mut defaults, &mut input, "decode");
        assert_eq!(input.choice("alphabet"), "detect");
        assert_eq!(input.number("width"), 20, "the user changed the value");
        change_mode(&mut defaults, &mut input, "encode");
        assert_eq!(input.choice("alphabet"), "standard");
        assert_eq!(input.number("width"), 20);
    }

    #[test]
    fn a_choice_of_the_user_stays_while_the_mode_offers_it() {
        let (mut defaults, mut input) = (Defaults::default(), Input::new("decode"));
        show(&mut defaults, &mut input);
        input.set("alphabet", Value::Choice("standard"));
        show(&mut defaults, &mut input);
        // The value is the default of the other mode, but the user selected it.
        change_mode(&mut defaults, &mut input, "encode");
        change_mode(&mut defaults, &mut input, "decode");
        assert_eq!(input.choice("alphabet"), "standard");

        input.set("alphabet", Value::Choice("detect"));
        show(&mut defaults, &mut input);
        change_mode(&mut defaults, &mut input, "encode");
        assert_eq!(input.choice("alphabet"), "standard");
        change_mode(&mut defaults, &mut input, "decode");
        assert_eq!(input.choice("alphabet"), "detect");
    }

    #[test]
    fn a_choice_that_the_mode_does_not_offer_becomes_the_default() {
        let mut defaults = Defaults::default();
        let mut input = Input::new("encode").with_choice("alphabet", "hex");
        show(&mut defaults, &mut input);
        assert_eq!(input.choice("alphabet"), "standard");
        change_mode(&mut defaults, &mut input, "decode");
        assert_eq!(input.choice("alphabet"), "detect");
    }
}
