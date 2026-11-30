//! The rows of the Validation page, generated from the rule table (P14 §5.3).

use std::collections::BTreeMap;

use theos_content::finding::Severity;
use theos_content::parts;
use theos_content::rules::{self, RuleClass, RuleInfo};
use theos_content::settings::{self, SettingsProblem};

use super::Layer;
use super::layers::LayerFile;
use super::resolve::Layered;
use super::view::RuleRow;

/// The rule rows and the project-file problems that belong to no row.
pub struct RulesPage {
    /// One row per rule.
    pub rows: Vec<RuleRow>,
    /// Problems of the project file that name no rule, plus a parse failure of the file.
    pub problems: Vec<String>,
}

/// Builds the rows. A project problem belongs to a rule's row when its message names the rule
/// id (the messages of `theos_content::settings` name the rule the entry is about).
#[must_use]
pub fn page(layered: &Layered) -> RulesPage {
    let table = match parts::builtin() {
        Ok(registry) => rules::all(&registry),
        Err(error) => {
            tracing::error!(%error, "the built-in parts do not load; no rule rows");
            Vec::new()
        }
    };
    let text = layered.project.as_ref().map(LayerFile::render);
    let text = text.as_deref().map(|t| t.trim_start_matches('\u{feff}'));
    let parsed = settings::parse(text, &table);
    let mut used = vec![false; parsed.problems.len()];
    let rows = table
        .iter()
        .map(|info| {
            let mut problems = Vec::new();
            for (i, problem) in parsed.problems.iter().enumerate() {
                if names(problem, info.id) {
                    used[i] = true;
                    problems.push(problem.message.clone());
                }
            }
            row(info, &parsed.settings.severities, problems)
        })
        .collect();
    let mut problems: Vec<String> = layered.project_problem.iter().cloned().collect();
    problems.extend(
        parsed
            .problems
            .iter()
            .zip(&used)
            .filter(|(_, used)| !**used)
            .map(|(p, _)| p.message.clone()),
    );
    RulesPage { rows, problems }
}

fn names(problem: &SettingsProblem, id: &str) -> bool {
    problem.message.split_whitespace().any(|word| word == id)
}

fn row(info: &RuleInfo, configured: &BTreeMap<String, Severity>, problems: Vec<String>) -> RuleRow {
    let severity = rules::effective(info, configured.get(info.id).copied());
    let guardrail = rules::is_guardrail(info.id);
    // `configured` holds only valid entries: an invalid value has no effect, so no Project layer.
    let named = configured.contains_key(info.id);
    let configurable = info.class == RuleClass::Configurable && !guardrail;
    let class = if guardrail {
        RuleClass::Guardrail
    } else {
        info.class
    };
    let default = rules::effective(info, None);
    RuleRow {
        id: info.id.to_string(),
        group: info.group().to_string(),
        class: class.as_str().to_string(),
        severity: severity.as_str().to_string(),
        layer: if named && configurable {
            Layer::Project
        } else {
            Layer::Default
        },
        changed: named && configurable && severity != default,
        choices: if configurable {
            vec!["error".to_string(), "warning".to_string()]
        } else {
            Vec::new()
        },
        problems,
    }
}
