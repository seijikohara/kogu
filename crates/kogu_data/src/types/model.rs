//! The types of a program without the syntax of a language.

use std::collections::HashMap;

use kogu_tool::{Control, Problem, format as texts};

use super::names::{Names, singular, type_name};
use crate::shape::{Object, Shape, Whole};

/// The highest number of types. More types are not useful for a reader. The limit also keeps
/// the search for equal types fast.
const MAX_DECLARATIONS: usize = 10_000;

/// A type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Type {
    /// Each value. The examples have no value, or the language has no type for all of them.
    Any,
    /// A truth value.
    Boolean,
    /// A whole number. The model never contains [`Whole::Signed`].
    Integer(Whole),
    /// A number with a fraction.
    Number,
    /// A text.
    Text,
    /// A list with a type for its entries.
    List(Box<Self>),
    /// An object. The number is the position in [`Model::declarations`].
    Object(usize),
    /// One of several types.
    Union(Vec<Self>),
    /// A type or null.
    Nullable(Box<Self>),
}

impl Type {
    /// Returns the type without null, and whether null is possible.
    pub fn without_null(&self) -> (&Self, bool) {
        match self {
            Self::Nullable(inner) => (inner, true),
            other => (other, false),
        }
    }

    /// Returns whether the type or a type inside it passes a test.
    fn has(&self, test: &impl Fn(&Self) -> bool) -> bool {
        test(self)
            || match self {
                Self::List(inner) | Self::Nullable(inner) => inner.has(test),
                Self::Union(types) => types.iter().any(|inner| inner.has(test)),
                _ => false,
            }
    }
}

/// The type of an object.
#[derive(Debug)]
pub struct Declaration {
    /// The name.
    pub name: String,
    /// The keys in the order of the source.
    pub properties: Vec<Property>,
}

impl Declaration {
    /// Returns the keys.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.properties.iter().map(|property| property.key.as_str())
    }
}

/// A key of an object.
#[derive(Debug)]
pub struct Property {
    /// The key in the source.
    pub key: String,
    /// The type of the values.
    pub kind: Type,
    /// Whether an object can miss the key.
    pub is_optional: bool,
}

/// The types for a value.
#[derive(Debug)]
pub struct Model {
    /// The name of the complete value.
    pub name: String,
    /// The type of the complete value.
    pub root: Type,
    /// The types of all objects. The type of the complete value is the first one.
    pub declarations: Vec<Declaration>,
    /// The positions of the declarations. A type comes after all types that it uses.
    pub used_first: Vec<usize>,
}

impl Model {
    /// Creates the types for a shape.
    ///
    /// No type gets a name in `reserved`. A place with several types has the type
    /// [`Type::Any`] if the language does not have unions.
    ///
    /// # Errors
    ///
    /// Returns a problem if the shape needs too many types, or if the user canceled the tool.
    pub fn new(
        mut shape: Shape,
        name: &str,
        reserved: &'static [&'static str],
        has_unions: bool,
        control: &Control,
    ) -> Result<Self, Problem> {
        simplify(&mut shape);
        let mut names = Names::new(reserved);
        let name = names.add(&type_name(name));
        let mut builder = Builder {
            has_unions,
            control,
            names,
            declarations: Vec::new(),
            used_first: Vec::new(),
            known: HashMap::new(),
        };
        let root = match &shape.object {
            // Null is often an empty document of YAML. The type for null needs a second name.
            Some(object) if variants(&shape) == 1 => builder.declare(object, name.clone())?,
            _ => {
                let entry = singular(&name).unwrap_or_else(|| format!("{name}Item"));
                builder.kind(&shape, &entry)?
            }
        };
        Ok(Self {
            name,
            root,
            declarations: builder.declarations,
            used_first: builder.used_first,
        })
    }

    /// Returns whether a type in the model passes a test.
    pub fn has(&self, test: impl Fn(&Type) -> bool) -> bool {
        let mut properties = self.declarations.iter().flat_map(|item| &item.properties);
        self.root.has(&test) || properties.any(|property| property.kind.has(&test))
    }

    /// Returns whether the complete value needs its own name, because it is not an object.
    pub const fn needs_alias(&self) -> bool {
        !matches!(self.root, Type::Object(_))
    }

    /// Returns the name of an object.
    pub fn object_name(&self, position: usize) -> &str {
        let declaration = self.declarations.get(position);
        declaration.map_or("", |declaration| declaration.name.as_str())
    }
}

/// Removes the differences that have no effect on a type.
fn simplify(shape: &mut Shape) {
    shape.text = shape.text.map(|_| crate::shape::Form::Other);
    shape.whole = shape.whole.map(|whole| match whole {
        _ if shape.has_fraction => Whole::Exact,
        Whole::Signed => Whole::Exact,
        // No type with 64 bits has both numbers.
        Whole::Unsigned if shape.has_negative => Whole::Huge,
        other => other,
    });
    shape.has_negative = false;
    if let Some(items) = &mut shape.items {
        simplify(items);
    }
    if let Some(object) = &mut shape.object {
        for field in &mut object.fields {
            simplify(&mut field.shape);
        }
    }
}

/// Returns the number of different types at a place. Null is not a type.
fn variants(shape: &Shape) -> usize {
    [
        shape.has_boolean,
        shape.whole.is_some() || shape.has_fraction,
        shape.text.is_some(),
        shape.items.is_some(),
        shape.object.is_some(),
    ]
    .into_iter()
    .map(usize::from)
    .sum()
}

struct Builder<'a> {
    has_unions: bool,
    control: &'a Control,
    names: Names,
    declarations: Vec<Declaration>,
    used_first: Vec<usize>,
    /// The objects for each name without a number. Two equal objects with the same name share
    /// a type.
    known: HashMap<String, Vec<(&'a Object, usize)>>,
}

impl<'a> Builder<'a> {
    fn kind(&mut self, shape: &'a Shape, key: &str) -> Result<Type, Problem> {
        if variants(shape) > 1 && !self.has_unions {
            return Ok(Type::Any);
        }
        let mut types = Vec::new();
        if shape.has_boolean {
            types.push(Type::Boolean);
        }
        match shape.whole {
            _ if shape.has_fraction => types.push(Type::Number),
            Some(whole) => types.push(Type::Integer(whole)),
            None => {}
        }
        if shape.text.is_some() {
            types.push(Type::Text);
        }
        if let Some(items) = &shape.items {
            let entry = singular(key).unwrap_or_else(|| key.to_owned());
            types.push(Type::List(Box::new(self.kind(items, &entry)?)));
        }
        if let Some(object) = &shape.object {
            types.push(self.object(object, &type_name(key))?);
        }
        let kind = match types.len() {
            0 => return Ok(Type::Any),
            1 => types.remove(0),
            _ => Type::Union(types),
        };
        Ok(if shape.has_null {
            Type::Nullable(Box::new(kind))
        } else {
            kind
        })
    }

    /// Returns the type of an object, and declares the type at its first occurrence.
    fn object(&mut self, object: &'a Object, name: &str) -> Result<Type, Problem> {
        let known = self.known.get(name).into_iter().flatten();
        if let Some((_, position)) = known.into_iter().find(|(known, _)| *known == object) {
            return Ok(Type::Object(*position));
        }
        let position = self.declarations.len();
        let known = self.known.entry(name.to_owned()).or_default();
        known.push((object, position));
        let name = self.names.add(name);
        self.declare(object, name)
    }

    fn declare(&mut self, object: &'a Object, name: String) -> Result<Type, Problem> {
        self.control.check()?;
        let position = self.declarations.len();
        if position == MAX_DECLARATIONS {
            let limit = texts::count(MAX_DECLARATIONS, "type");
            return Err(
                Problem::new(format!("The content needs more than {limit}."))
                    .hint("Use a smaller part of the content as the example."),
            );
        }
        // The position belongs to the object before its values add their own types.
        self.declarations.push(Declaration {
            name,
            properties: Vec::new(),
        });
        let mut properties = Vec::with_capacity(object.fields.len());
        for field in &object.fields {
            properties.push(Property {
                key: field.key.clone(),
                kind: self.kind(&field.shape, &field.key)?,
                is_optional: object.is_optional(field),
            });
        }
        if let Some(declaration) = self.declarations.get_mut(position) {
            declaration.properties = properties;
        }
        self.used_first.push(position);
        Ok(Type::Object(position))
    }
}
