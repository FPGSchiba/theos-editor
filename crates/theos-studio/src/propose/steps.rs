//! The steps of a proposal (spec §5.5), as the JSON of `codex_propose` gives them. Each maps
//! onto one P06 command (`step_command`).

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};

/// One step of a proposal; each is one P06 command.
#[derive(Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    /// A new record of `kind`, built like `theos new` builds it.
    Create {
        /// The kind.
        kind: String,
        /// The id; for a numbered kind the next number of the session's block when absent.
        id: Option<String>,
        /// Front-matter fields to set.
        #[serde(default)]
        fields: Map<String, Value>,
        /// The body, replacing the template's.
        body: Option<String>,
    },
    /// Text changes of a record: each `old` must occur exactly once.
    Edit {
        /// The record.
        id: String,
        /// The changes.
        edits: Vec<TextChange>,
    },
    /// Front-matter fields to set; `null` removes a field.
    Set {
        /// The record.
        id: String,
        /// The fields.
        fields: Map<String, Value>,
    },
    /// The whole new text of a record.
    Write {
        /// The record.
        id: String,
        /// The text.
        text: String,
    },
    /// Deletes a record.
    Delete {
        /// The record.
        id: String,
    },
    /// Renames a record's id, with its file and every link to it.
    Rename {
        /// The record.
        id: String,
        /// The new id.
        to: String,
    },
}

/// One text change of an `edit` step.
#[derive(Deserialize, JsonSchema, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TextChange {
    /// The text to replace; it must occur exactly once in the record.
    pub old: String,
    /// The text that takes its place.
    pub new: String,
}

/// A proposal: its summary (the commit's subject) and its steps.
#[derive(Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProposalRequest {
    /// The commit's subject; the review list shows it.
    pub summary: String,
    /// The steps, run in order.
    pub steps: Vec<Step>,
}

impl Step {
    /// The id of the existing record the step names; `None` for `create`.
    #[must_use]
    pub fn named_id(&self) -> Option<&str> {
        match self {
            Step::Create { .. } => None,
            Step::Edit { id, .. }
            | Step::Set { id, .. }
            | Step::Write { id, .. }
            | Step::Delete { id }
            | Step::Rename { id, .. } => Some(id),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_read_from_json() -> Result<(), serde_json::Error> {
        let steps: Vec<Step> = serde_json::from_value(serde_json::json!([
            { "op": "create", "kind": "truth" },
            { "op": "edit", "id": "T-1", "edits": [{ "old": "a", "new": "b" }] },
            { "op": "set", "id": "T-1", "fields": { "title": "t", "gate": null } },
            { "op": "write", "id": "T-1", "text": "x" },
            { "op": "delete", "id": "T-1" },
            { "op": "rename", "id": "T-1", "to": "T-2" }
        ]))?;
        assert_eq!(
            steps.iter().map(Step::named_id).collect::<Vec<_>>(),
            [
                None,
                Some("T-1"),
                Some("T-1"),
                Some("T-1"),
                Some("T-1"),
                Some("T-1")
            ]
        );
        let unknown = serde_json::from_value::<Step>(
            serde_json::json!({ "op": "delete", "id": "T-1", "extra": 1 }),
        );
        assert!(unknown.is_err());
        Ok(())
    }
}
