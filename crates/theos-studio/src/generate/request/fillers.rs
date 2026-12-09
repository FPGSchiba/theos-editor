//! The fillers: input types that need more than the inputs rule checks (P09 §5.6). `number` and
//! `enum` need none; a new type is one module and one line in [`FILLERS`].

use serde_json::{Map, Value};
use theos_gen_protocol::{InputDecl, Recipe};

use super::FromVersion;
use super::feature;
use crate::generate::GenError;

/// What a filler may look at.
pub struct FillContext<'a> {
    /// The `from` version of the request, when it has one.
    pub from: Option<&'a FromVersion>,
    /// Whether the request has a plain `from` file instead of a version.
    pub from_file: bool,
}

/// A filler: checks or completes the value of one input of its type. The value is `null` when the
/// caller gave none.
pub type Filler = fn(&FillContext<'_>, &str, &InputDecl, &mut Value) -> Result<(), GenError>;

/// The fillers by input type.
pub const FILLERS: &[(&str, Filler)] = &[("feature", feature::fill), ("cameras", cameras)];

/// The `type` of a declaration as a recipe spells it.
fn type_name(decl: &InputDecl) -> &str {
    match decl {
        InputDecl::Number { .. } => "number",
        InputDecl::Enum { .. } => "enum",
        InputDecl::Feature { .. } => "feature",
        InputDecl::Cameras => "cameras",
        InputDecl::Other { type_name, .. } => type_name,
    }
}

/// Runs the filler of every input of `recipe` whose type has one.
pub(super) fn fill(
    ctx: &FillContext<'_>,
    recipe: &Recipe,
    inputs: &mut Map<String, Value>,
) -> Result<(), GenError> {
    for (name, decl) in &recipe.inputs {
        let Some((_, filler)) = FILLERS.iter().find(|(ty, _)| *ty == type_name(decl)) else {
            continue;
        };
        let mut value = inputs.remove(name).unwrap_or(Value::Null);
        filler(ctx, name, decl, &mut value)?;
        if !value.is_null() {
            inputs.insert(name.clone(), value);
        }
    }
    Ok(())
}

/// P22 registers the real filler; until then a recipe with a `cameras` input cannot run.
fn cameras(
    _ctx: &FillContext<'_>,
    _name: &str,
    _decl: &InputDecl,
    _value: &mut Value,
) -> Result<(), GenError> {
    Err(GenError::Refused(
        "input type cameras needs the map cameras of P22".to_owned(),
    ))
}
