//! The conformance check of `cargo xtask generator-check` (P09 §5.3): runs one recipe of a
//! generator and reports every rule of the protocol the generator broke.

use std::ffi::OsString;
use std::time::Duration;

use serde_json::Map;

use crate::process::{self, Cancel, Options, Outcome, Sinks};
use crate::rules::{self, Violation};
use crate::{Description, InputDecl, PROTOCOL, Recipe, Request};

/// What a conformance check found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// The rules the generator broke.
    pub violations: Vec<Violation>,
    /// Things worth knowing that are no violation, for example recipes that were not run.
    pub notes: Vec<String>,
}

impl Report {
    /// Whether the generator broke no rule.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.violations.is_empty()
    }

    fn fail(violation: Violation, notes: Vec<String>) -> Self {
        Self {
            violations: vec![violation],
            notes,
        }
    }
}

/// The seed of the conformance run.
const SEED: u64 = 1;

/// Describes the generator, checks the description and runs one recipe with seed 1 into a
/// temporary folder. The recipe is `recipe`, or else the first one that can run without a person
/// (every input is a number or an enum with a default).
///
/// Describe-phase violations are all listed (the client parses the answer, the rules are applied
/// here); run-phase violations stop at the first one the client finds.
#[must_use]
pub fn check(command: &[OsString], recipe: Option<&str>, timeout: Duration) -> Report {
    let opts = Options {
        timeout: Some(timeout),
        cwd: None,
    };
    let cancel = Cancel::new();
    let description = match process::describe_unchecked(command, &opts, &cancel) {
        Outcome::Ok(description) => description,
        other => return Report::fail(from_outcome(other, "process.describe"), Vec::new()),
    };
    let mut report = Report {
        violations: rules::describe(&description),
        notes: Vec::new(),
    };
    if !report.passed() {
        return report;
    }
    let Some(chosen) = pick(&description, recipe, &mut report.notes) else {
        let detail = match recipe {
            Some(id) => format!("the generator has no recipe `{id}`"),
            None => "no recipe can run without inputs a person must give".to_owned(),
        };
        report
            .violations
            .push(Violation::new("conformance.no-recipe", detail));
        return report;
    };
    let inputs = match rules::inputs(chosen, &Map::new()) {
        Ok(inputs) => inputs,
        Err(violation) => {
            report.violations.push(violation);
            return report;
        }
    };
    let request = Request {
        protocol: PROTOCOL,
        recipe: chosen.id.clone(),
        seed: SEED,
        inputs,
        from: None,
        notes: Vec::new(),
    };
    let out = match tempfile::tempdir() {
        Ok(out) => out,
        Err(error) => {
            report.violations.push(Violation::new(
                "conformance.out-dir",
                format!("cannot create the temporary output folder: {error}"),
            ));
            return report;
        }
    };
    let mut sinks = Sinks {
        on_event: &mut |_| {},
        on_log: &mut |_| {},
    };
    match process::run(
        command,
        &description,
        &request,
        out.path(),
        &opts,
        &cancel,
        &mut sinks,
    ) {
        Outcome::Ok(_) => {}
        other => report.violations.push(from_outcome(other, "process.exit")),
    }
    report
}

/// The recipe to run: the named one, or the first runnable one; skipped ones go into `notes`.
fn pick<'a>(
    description: &'a Description,
    wanted: Option<&str>,
    notes: &mut Vec<String>,
) -> Option<&'a Recipe> {
    if let Some(id) = wanted {
        return description.recipes.iter().find(|r| r.id == id);
    }
    let mut chosen = None;
    for recipe in &description.recipes {
        if chosen.is_some() {
            continue;
        }
        if runnable(recipe) {
            chosen = Some(recipe);
        } else {
            notes.push(format!(
                "recipe `{}` was skipped: it needs inputs the checker cannot fill",
                recipe.id
            ));
        }
    }
    chosen
}

/// Whether the checker can fill every input of the recipe from defaults (an input of an unknown
/// type counts when its declaration names a default).
fn runnable(recipe: &Recipe) -> bool {
    recipe.inputs.values().all(|decl| {
        matches!(
            decl,
            InputDecl::Number {
                default: Some(_),
                ..
            } | InputDecl::Enum {
                default: Some(_),
                ..
            }
        ) || matches!(decl, InputDecl::Other { raw, .. } if raw.get("default").is_some())
    })
}

/// The violation a client outcome that is no success stands for. `failed_rule` names the rule of
/// a failed process.
fn from_outcome<T>(outcome: Outcome<T>, failed_rule: &'static str) -> Violation {
    match outcome {
        Outcome::Violation(violation) => violation,
        Outcome::Failed { message, exit } => {
            let detail = match exit {
                Some(code) => format!("{message} (exit code {code})"),
                None => message,
            };
            Violation::new(failed_rule, detail)
        }
        Outcome::TimedOut => Violation::new("process.timeout", "the generator ran out of time"),
        // No cancel source exists here; treat it like a timeout.
        Outcome::Cancelled => Violation::new("process.timeout", "the run was cancelled"),
        Outcome::Ok(_) => Violation::new("conformance.internal", "an Ok outcome is no failure"),
    }
}
