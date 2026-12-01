//! `script_propose` (spec §5.5): a structured script becomes the steps of one proposal. The
//! beats are written by the beat renderer, so the agent never hand-writes the `## Beat` syntax.

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value};
use theos_content::body::{BeatDraft, render_beats};
use theos_content::{Record, decode};

use theos_vcs::Git;

use super::error::ProposeError;
use super::run::{Proposed, propose_built};
use super::step_command::record_path;
use super::steps::{ProposalRequest, Step};
use crate::create::{patched, raw_value};
use crate::report::report;
use crate::session::Session;

/// A script as an agent sends it.
#[derive(Deserialize, JsonSchema, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ScriptRequest {
    /// The commit's subject; the review list shows it.
    pub summary: String,
    /// The script's id; absent for a new script, which takes the next number of the session's
    /// block. An id that is in the project replaces that script's body and updates its fields.
    pub id: Option<String>,
    /// The title.
    pub title: String,
    /// The places the script is set in (ids), the `where` field.
    pub r#where: Vec<String>,
    /// Other front-matter fields to set.
    #[serde(default)]
    pub fields: Map<String, Value>,
    /// Text before the first beat.
    pub intro: Option<String>,
    /// The beats, in order; they are numbered from 1.
    pub beats: Vec<BeatInput>,
}

/// One beat of a script.
#[derive(Deserialize, JsonSchema, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct BeatInput {
    /// The name after the dash of the beat's heading.
    pub name: String,
    /// The place of the beat (`at::`, an id inside the script's `where`).
    pub at: Option<String>,
    /// Who is present (`with::`, ids).
    #[serde(default)]
    pub with: Vec<String>,
    /// Who speaks (`says::`, ids).
    #[serde(default)]
    pub says: Vec<String>,
    /// What the beat reveals (`reveals::`, ids).
    #[serde(default)]
    pub reveals: Vec<String>,
    /// The moment (`when::`, a bare word such as `T1`).
    pub when: Option<String>,
    /// The prose after the attribute lines.
    #[serde(default)]
    pub text: String,
}

impl From<&BeatInput> for BeatDraft {
    fn from(beat: &BeatInput) -> Self {
        BeatDraft {
            name: beat.name.clone(),
            at: beat.at.clone(),
            with: beat.with.clone(),
            says: beat.says.clone(),
            reveals: beat.reveals.clone(),
            when: beat.when.clone(),
            text: beat.text.clone(),
        }
    }
}

/// Proposes the script of `request` in the session, as [`propose`](super::propose) does, with
/// the tool name `script_propose`. The step is written after the session is brought current, so
/// a paused or closed session answers so first, and a script the human changed since is
/// rewritten from the human's text.
///
/// # Errors
///
/// As [`propose`](super::propose), and those of [`script_steps`].
pub fn script_propose(
    session: &mut Session,
    git: &Git,
    request: &ScriptRequest,
) -> Result<Proposed, ProposeError> {
    propose_built(
        session,
        git,
        "script_propose",
        &request.summary,
        &|session| Ok(script_steps(session, request)?.steps),
    )
}

/// The proposal of `request`: a `create` of a new script, or a `write` of an existing one.
///
/// # Errors
///
/// [`ProposeError::Script`] for a beat or field that cannot be written or an `id` of a record
/// that is not a script, and the errors of reading the session's workspace.
pub fn script_steps(
    session: &mut Session,
    request: &ScriptRequest,
) -> Result<ProposalRequest, ProposeError> {
    let bad = |message: String| ProposeError::Script { message };
    let beats: Vec<BeatDraft> = request.beats.iter().map(BeatDraft::from).collect();
    let rendered = render_beats(&beats).map_err(|error| bad(error.to_string()))?;
    let body = body_of(request.intro.as_deref(), &rendered);

    let mut fields = Map::new();
    for (key, value) in &request.fields {
        if ["id", "kind", "title", "where"].contains(&key.as_str()) {
            return Err(bad(format!(
                "`{key}` is set by the script's own properties, not by `fields`"
            )));
        }
        fields.insert(key.clone(), value.clone());
    }
    fields.insert("title".to_owned(), Value::String(request.title.clone()));
    fields.insert(
        "where".to_owned(),
        Value::Array(request.r#where.iter().cloned().map(Value::String).collect()),
    );

    let step = match existing(session, request.id.as_deref())? {
        None => Step::Create {
            kind: "script".to_owned(),
            id: request.id.clone(),
            fields,
            body: Some(body),
        },
        Some(id) => Step::Write {
            text: rewritten(session, &id, &fields, &body)?,
            id,
        },
    };
    Ok(ProposalRequest {
        summary: request.summary.clone(),
        steps: vec![step],
    })
}

/// The intro, a blank line and the beats; one newline ends it.
fn body_of(intro: Option<&str>, beats: &str) -> String {
    let parts: Vec<&str> = [intro.unwrap_or(""), beats]
        .into_iter()
        .map(str::trim_end)
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        String::new()
    } else {
        format!("{}\n", parts.join("\n\n"))
    }
}

/// `id` when the session's index has it as a script; [`ProposeError::Script`] when it is a
/// record of another kind.
fn existing(session: &mut Session, id: Option<&str>) -> Result<Option<String>, ProposeError> {
    let Some(id) = id else { return Ok(None) };
    let workspace = session.workspace()?;
    let Some(found) = workspace.index().record(id)?.into_iter().next() else {
        return Ok(None);
    };
    match found.kind.as_deref() {
        Some("script") => Ok(Some(id.to_owned())),
        kind => Err(ProposeError::Script {
            message: format!(
                "`{id}` is a {}, not a script",
                kind.unwrap_or("record without a kind")
            ),
        }),
    }
}

/// The text of the script `id` with `fields` patched into its front matter and `body` as body.
fn rewritten(
    session: &mut Session,
    id: &str,
    fields: &Map<String, Value>,
    body: &str,
) -> Result<String, ProposeError> {
    let bad = |message: String| ProposeError::Script { message };
    let workspace = session.workspace()?;
    let path = record_path(workspace, id, 0)?;
    let (bytes, _) = workspace
        .read(&path)
        .map_err(|source| ProposeError::Command { step: 0, source })?
        .ok_or_else(|| ProposeError::UnknownRecord { id: id.to_owned() })?;
    let text = decode(&bytes).map_err(|error| bad(format!("{path}: {error}")))?;
    let record = Record::parse(text).map_err(|error| bad(format!("{path}: {error}")))?;
    let spec = workspace
        .registry()
        .kind("script")
        .ok_or_else(|| bad("there is no kind `script`".to_owned()))?;
    let raw = fields
        .iter()
        .map(|(key, value)| {
            raw_value(value)
                .map(|value| (key.clone(), value))
                .map_err(|message| bad(format!("{key}: {message}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let record = patched(record, spec, None, &raw).map_err(|error| bad(report(&error)))?;
    let head = &record.text()[..record.body_span().start];
    Ok(format!("{head}{body}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_layout() {
        assert_eq!(
            body_of(Some("Intro.\n\n"), "## Beat 1\n"),
            "Intro.\n\n## Beat 1\n"
        );
        assert_eq!(body_of(None, "## Beat 1\n\n"), "## Beat 1\n");
        assert_eq!(body_of(Some(" "), ""), "");
    }
}
