//! Rules of a request's inputs.

use serde_json::{Map, Value};

use super::Violation;
use crate::{InputDecl, Recipe};

/// Checks the given inputs against the recipe's declarations and returns them with the defaults
/// filled in. `feature` and `cameras` inputs may stay absent: the editor fills them later. An
/// absent input of an unknown type is sent with the default its declaration names; one without a
/// default, or one the caller sets, is `inputs.type`.
///
/// # Errors
/// The first [`Violation`] found: `inputs.unknown`, `inputs.type`, `inputs.integer`,
/// `inputs.range`, `inputs.enum`, `inputs.feature` or `inputs.missing`.
pub fn inputs(
    recipe: &Recipe,
    given: &Map<String, Value>,
) -> Result<Map<String, Value>, Violation> {
    if let Some(name) = given.keys().find(|k| !recipe.inputs.contains_key(*k)) {
        return Err(Violation::new(
            "inputs.unknown",
            format!("input `{name}` is not declared by recipe `{}`", recipe.id),
        ));
    }
    let mut out = Map::new();
    for (name, decl) in &recipe.inputs {
        match given.get(name) {
            Some(value) => {
                check_value(name, decl, value)?;
                out.insert(name.clone(), value.clone());
            }
            None => {
                if let Some(default) = default_of(decl) {
                    out.insert(name.clone(), default);
                } else if let InputDecl::Other { type_name, .. } = decl {
                    return Err(Violation::new(
                        "inputs.type",
                        format!(
                            "input `{name}` has type `{type_name}`, which this editor cannot fill"
                        ),
                    ));
                } else if !matches!(decl, InputDecl::Feature { .. } | InputDecl::Cameras) {
                    return Err(Violation::new(
                        "inputs.missing",
                        format!("input `{name}` has no default and was not given"),
                    ));
                }
            }
        }
    }
    Ok(out)
}

/// The default of a declaration, as a JSON value.
fn default_of(decl: &InputDecl) -> Option<Value> {
    match decl {
        InputDecl::Number { default, .. } => default.map(number_value),
        InputDecl::Enum { default, .. } => default.clone().map(Value::String),
        InputDecl::Other { raw, .. } => raw.get("default").cloned(),
        InputDecl::Feature { .. } | InputDecl::Cameras => None,
    }
}

/// A whole number as an integer, anything else as a float: the text of `1.0` is `1`.
fn number_value(n: f64) -> Value {
    serde_json::from_str(&n.to_string()).unwrap_or_else(|_| Value::from(n))
}

fn check_value(name: &str, decl: &InputDecl, value: &Value) -> Result<(), Violation> {
    match decl {
        InputDecl::Number {
            min, max, integer, ..
        } => {
            let n = value.as_f64().ok_or_else(|| {
                Violation::new("inputs.type", format!("input `{name}` must be a number"))
            })?;
            if *integer && n.fract() != 0.0 {
                return Err(Violation::new(
                    "inputs.integer",
                    format!("input `{name}` must be a whole number, got {n}"),
                ));
            }
            if min.is_some_and(|lo| n < lo) || max.is_some_and(|hi| n > hi) {
                return Err(Violation::new(
                    "inputs.range",
                    format!("input `{name}` is {n}, outside {}", range_text(*min, *max)),
                ));
            }
            Ok(())
        }
        InputDecl::Enum { values, .. } => {
            let text = value.as_str().ok_or_else(|| {
                Violation::new("inputs.type", format!("input `{name}` must be a string"))
            })?;
            if values.iter().any(|v| v == text) {
                Ok(())
            } else {
                Err(Violation::new(
                    "inputs.enum",
                    format!("input `{name}` is `{text}`, expected one of {values:?}"),
                ))
            }
        }
        InputDecl::Feature { .. } if value.is_string() => Ok(()),
        InputDecl::Feature { .. } => Err(Violation::new(
            "inputs.feature",
            format!("input `{name}` must be a feature id string"),
        )),
        InputDecl::Cameras => Ok(()),
        InputDecl::Other { type_name, .. } => Err(Violation::new(
            "inputs.type",
            format!("input `{name}` has the unsupported type `{type_name}`"),
        )),
    }
}

fn range_text(min: Option<f64>, max: Option<f64>) -> String {
    match (min, max) {
        (Some(lo), Some(hi)) => format!("{lo}..={hi}"),
        (Some(lo), None) => format!("at least {lo}"),
        (None, Some(hi)) => format!("at most {hi}"),
        (None, None) => "its range".into(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::json;

    use super::*;
    use crate::InputDecl;

    fn recipe() -> Recipe {
        let decls = json!({
            "floor": {"type": "number", "default": 1, "min": 1, "max": 10, "integer": true},
            "season": {"type": "enum", "values": ["spring", "autumn"], "default": "spring"},
            "needed": {"type": "number"},
            "feature": {"type": "feature"},
            "cameras": {"type": "cameras"}
        });
        Recipe {
            id: "r".into(),
            title: "R".into(),
            inputs: serde_json::from_value::<BTreeMap<String, InputDecl>>(decls).unwrap(),
            seeded: true,
        }
    }

    fn given(v: Value) -> Map<String, Value> {
        match v {
            Value::Object(map) => map,
            other => panic!("not an object: {other}"),
        }
    }

    fn rule(v: Value) -> &'static str {
        inputs(&recipe(), &given(v)).unwrap_err().rule
    }

    #[test]
    // AC: CE-29.6
    fn a_number_above_max_is_refused() {
        assert_eq!(rule(json!({"needed": 1, "floor": 11})), "inputs.range");
        assert_eq!(rule(json!({"needed": 1, "floor": 0})), "inputs.range");
    }

    #[test]
    // AC: CE-29.6
    fn a_fraction_for_an_integer_input_is_refused() {
        assert_eq!(rule(json!({"needed": 1, "floor": 2.5})), "inputs.integer");
    }

    #[test]
    // AC: CE-29.6
    fn absent_inputs_are_filled_with_their_defaults() {
        let out = inputs(&recipe(), &given(json!({"needed": 4.5}))).unwrap();
        assert_eq!(out["floor"], json!(1));
        assert_eq!(out["season"], json!("spring"));
        assert_eq!(out["needed"], json!(4.5));
        assert!(!out.contains_key("feature") && !out.contains_key("cameras"));
    }

    #[test]
    // AC: CE-29.6
    fn an_enum_value_outside_values_is_refused() {
        assert_eq!(
            rule(json!({"needed": 1, "season": "winter"})),
            "inputs.enum"
        );
    }

    #[test]
    // AC: CE-29.6
    fn an_undeclared_input_is_refused() {
        assert_eq!(rule(json!({"needed": 1, "nope": 1})), "inputs.unknown");
    }

    #[test]
    // AC: CE-29.6
    fn a_declared_input_without_default_must_be_given() {
        assert_eq!(rule(json!({})), "inputs.missing");
    }

    #[test]
    // AC: CE-29.6
    fn a_feature_must_be_a_string() {
        assert_eq!(rule(json!({"needed": 1, "feature": 3})), "inputs.feature");
        let out = inputs(&recipe(), &given(json!({"needed": 1, "feature": "town-2"}))).unwrap();
        assert_eq!(out["feature"], json!("town-2"));
    }

    #[test]
    // AC: CE-29.6
    fn values_of_the_wrong_json_type_are_refused() {
        assert_eq!(rule(json!({"needed": "x"})), "inputs.type");
        assert_eq!(rule(json!({"needed": 1, "season": 2})), "inputs.type");
    }

    #[test]
    // AC: CE-29.6
    fn an_input_of_an_unknown_type_names_the_type() {
        let decls = json!({"weird": {"type": "palette"}});
        let recipe = Recipe {
            id: "r".into(),
            title: "R".into(),
            inputs: serde_json::from_value::<BTreeMap<String, InputDecl>>(decls).unwrap(),
            seeded: true,
        };
        let err = inputs(&recipe, &given(json!({"weird": 1}))).unwrap_err();
        assert_eq!(err.rule, "inputs.type");
        assert!(err.detail.contains("palette"));
        let absent = inputs(&recipe, &given(json!({}))).unwrap_err();
        assert_eq!(absent.rule, "inputs.type");
        assert!(absent.detail.contains("palette"));
    }

    fn palette_recipe() -> Recipe {
        let decls = json!({"weird": {"type": "palette", "default": "warm"}});
        Recipe {
            id: "r".into(),
            title: "R".into(),
            inputs: serde_json::from_value::<BTreeMap<String, InputDecl>>(decls).unwrap(),
            seeded: true,
        }
    }

    #[test]
    // AC: CE-29.6
    fn an_absent_input_of_an_unknown_type_is_sent_with_its_declared_default() {
        let out = inputs(&palette_recipe(), &given(json!({}))).unwrap();
        assert_eq!(out["weird"], json!("warm"));
    }

    #[test]
    // AC: CE-29.6
    fn an_unknown_type_input_the_caller_sets_is_refused_even_with_a_default() {
        let err = inputs(&palette_recipe(), &given(json!({"weird": "cold"}))).unwrap_err();
        assert_eq!(err.rule, "inputs.type");
    }

    #[test]
    // AC: CE-29.6
    fn cameras_are_passed_through() {
        let cams = json!([{"id": "a"}]);
        let out = inputs(&recipe(), &given(json!({"needed": 1, "cameras": cams}))).unwrap();
        assert_eq!(out["cameras"], cams);
    }
}
