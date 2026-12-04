//! Rules of the `describe` answer.

use std::collections::BTreeSet;

use super::Violation;
use crate::{Description, InputDecl, PROTOCOL};

/// Checks a `describe` answer: the protocol is supported, name and version are set, recipe ids
/// are unique and every input declaration is well formed.
#[must_use]
pub fn describe(d: &Description) -> Vec<Violation> {
    let mut found = Vec::new();
    if d.protocol != PROTOCOL {
        found.push(Violation::new(
            "describe.protocol",
            format!(
                "protocol {} is not supported, expected {PROTOCOL}",
                d.protocol
            ),
        ));
    }
    if d.name.trim().is_empty() {
        found.push(Violation::new("describe.name", "`name` is empty"));
    }
    if d.version.trim().is_empty() {
        found.push(Violation::new("describe.name", "`version` is empty"));
    }
    let mut seen = BTreeSet::new();
    for recipe in &d.recipes {
        if !seen.insert(recipe.id.as_str()) {
            found.push(Violation::new(
                "describe.recipe-ids",
                format!("recipe id `{}` appears more than once", recipe.id),
            ));
        }
        for (name, decl) in &recipe.inputs {
            if let Some(problem) = declaration_problem(decl) {
                found.push(Violation::new(
                    "describe.input",
                    format!("recipe `{}` input `{name}`: {problem}", recipe.id),
                ));
            }
        }
    }
    found
}

/// What is wrong with one declaration, if anything.
fn declaration_problem(decl: &InputDecl) -> Option<String> {
    match decl {
        InputDecl::Number {
            default,
            min,
            max,
            integer,
        } => {
            if let (Some(lo), Some(hi)) = (min, max)
                && lo > hi
            {
                return Some(format!("min {lo} is above max {hi}"));
            }
            let value = (*default)?;
            if min.is_some_and(|lo| value < lo) || max.is_some_and(|hi| value > hi) {
                return Some(format!("default {value} is outside min and max"));
            }
            if *integer && value.fract() != 0.0 {
                return Some(format!("default {value} is not a whole number"));
            }
            None
        }
        InputDecl::Enum { values, default } => {
            let value = default.as_ref()?;
            (!values.contains(value)).then(|| format!("default `{value}` is not one of the values"))
        }
        InputDecl::Feature { .. } | InputDecl::Cameras | InputDecl::Other { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::InputDecl;
    use crate::rules::fixtures::example;

    fn rules_of(d: &Description) -> Vec<&'static str> {
        describe(d).iter().map(|v| v.rule).collect()
    }

    #[test]
    // AC: CE-29.5
    fn an_unsupported_protocol_is_a_violation() {
        let (mut d, _, _) = example();
        d.protocol = 2;
        assert_eq!(rules_of(&d), ["describe.protocol"]);
    }

    #[test]
    // AC: CE-29.5
    fn an_empty_name_or_version_is_a_violation() {
        let (mut d, _, _) = example();
        d.name.clear();
        d.version = " ".into();
        assert_eq!(rules_of(&d), ["describe.name", "describe.name"]);
    }

    #[test]
    // AC: CE-29.5
    fn duplicate_recipe_ids_are_a_violation() {
        let (mut d, _, _) = example();
        d.recipes.push(d.recipes[0].clone());
        assert_eq!(rules_of(&d), ["describe.recipe-ids"]);
    }

    #[test]
    // AC: CE-29.5
    fn malformed_input_declarations_are_violations() {
        let (mut d, _, _) = example();
        let num = |default, min, max, integer| InputDecl::Number {
            default,
            min,
            max,
            integer,
        };
        let inputs = &mut d.recipes[0].inputs;
        inputs.insert("a".into(), num(Some(0.0), Some(1.0), Some(10.0), false));
        inputs.insert("b".into(), num(Some(11.0), Some(1.0), Some(10.0), false));
        inputs.insert("c".into(), num(Some(1.5), None, None, true));
        inputs.insert("d".into(), num(None, Some(5.0), Some(1.0), false));
        inputs.insert(
            "e".into(),
            InputDecl::Enum {
                values: vec!["x".into()],
                default: Some("y".into()),
            },
        );
        inputs.insert("ok".into(), num(Some(2.0), Some(1.0), Some(10.0), true));
        let found = describe(&d);
        assert!(found.iter().all(|v| v.rule == "describe.input"));
        for n in ["a", "b", "c", "d", "e"] {
            let tag = format!("`{n}`");
            assert!(found.iter().any(|v| v.detail.contains(&tag)), "{n}");
        }
        assert_eq!(found.len(), 5);
    }
}
