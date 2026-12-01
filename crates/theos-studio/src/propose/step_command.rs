//! The P06 command of each proposal step. Steps name records by id, read in the session's
//! workspace right before the step runs, so a later step sees what an earlier one did.

use serde_json::{Map, Value};
use theos_content::{PatchOp, Record, decode};

use super::edit_text::text_edits;
use super::error::ProposeError;
use super::steps::Step;
use crate::command::{Base, Command, CommandError, Delete, Edit, Patch, Rename, Write};
use crate::create::{CreateError, IdSource, NewRecord, RecordRequest, raw_value};
use crate::session::SessionFile;
use crate::session::ids::{in_block, next_in_block};
use crate::workspace::Workspace;

impl Step {
    /// The P06 command of the step (number `step`), read from `workspace` as it is now. A
    /// `create` without an id takes the next number of the session's block from `file`.
    ///
    /// # Errors
    ///
    /// [`ProposeError::UnknownRecord`], [`ProposeError::IdNotReserved`], the edit errors, and
    /// [`ProposeError::Command`] for a request the command layer refuses.
    pub(crate) fn command(
        &self,
        step: usize,
        workspace: &Workspace,
        file: &mut SessionFile,
    ) -> Result<Box<dyn Command>, ProposeError> {
        let failed = |source: CommandError| ProposeError::Command { step, source };
        match self {
            Step::Create {
                kind,
                id,
                fields,
                body,
            } => create(
                workspace,
                file,
                kind,
                id.as_deref(),
                fields,
                body.as_deref(),
            )
            .map_err(|error| error.into_propose(step)),
            Step::Edit { id, edits } => {
                let (path, bytes, base) = current(workspace, id, step)?;
                let text = decode(&bytes).map_err(|source| {
                    failed(CommandError::Read {
                        path: path.clone(),
                        source,
                    })
                })?;
                let record = Record::parse(text).map_err(|source| {
                    failed(CommandError::Record {
                        path: path.clone(),
                        source,
                    })
                })?;
                let edits = text_edits(id, record.text(), edits)?;
                Ok(Box::new(Edit { path, base, edits }))
            }
            Step::Set { id, fields } => {
                let (path, _, base) = current(workspace, id, step)?;
                let ops = patch_ops(fields).map_err(|error| failed(error.into()))?;
                Ok(Box::new(Patch { path, base, ops }))
            }
            Step::Write { id, text } => {
                let (path, _, base) = current(workspace, id, step)?;
                Ok(Box::new(Write {
                    path,
                    base,
                    text: text.clone(),
                }))
            }
            Step::Delete { id } => {
                let (path, _, base) = current(workspace, id, step)?;
                Ok(Box::new(Delete { path, base }))
            }
            Step::Rename { id, to } => {
                record_path(workspace, id, step)?;
                Ok(Box::new(Rename {
                    id: id.clone(),
                    to: to.clone(),
                }))
            }
        }
    }
}

/// The path of the one record with `id` in the workspace's index.
///
/// # Errors
///
/// [`ProposeError::UnknownRecord`] when none has it, [`ProposeError::Command`] with
/// [`CommandError::Ambiguous`] when several do, and the index's error.
pub(crate) fn record_path(
    workspace: &Workspace,
    id: &str,
    step: usize,
) -> Result<String, ProposeError> {
    let found = workspace.index().record(id)?;
    match found.as_slice() {
        [] => Err(ProposeError::UnknownRecord { id: id.to_owned() }),
        [one] => Ok(one.path.clone()),
        many => Err(ProposeError::Command {
            step,
            source: CommandError::Ambiguous {
                id: id.to_owned(),
                paths: many.iter().map(|record| record.path.clone()).collect(),
            },
        }),
    }
}

/// The path, bytes and base of the record `id` as the worktree holds it now.
fn current(
    workspace: &Workspace,
    id: &str,
    step: usize,
) -> Result<(String, Vec<u8>, Base), ProposeError> {
    let path = record_path(workspace, id, step)?;
    let failed = |source: CommandError| ProposeError::Command { step, source };
    let (bytes, base) = workspace
        .read(&path)
        .map_err(failed)?
        .ok_or_else(|| ProposeError::UnknownRecord { id: id.to_owned() })?;
    Ok((path, bytes, base))
}

/// The patch operations of a `set` step: `null` removes a field.
fn patch_ops(fields: &Map<String, Value>) -> Result<Vec<PatchOp>, CreateError> {
    fields
        .iter()
        .map(|(key, value)| {
            if value.is_null() {
                return Ok(PatchOp::Remove { key: key.clone() });
            }
            let value = raw_value(value).map_err(|message| CreateError::Value {
                field: key.clone(),
                message,
            })?;
            Ok(PatchOp::Set {
                key: key.clone(),
                value,
            })
        })
        .collect()
}

/// Why a `create` step cannot be built.
enum CreateFailed {
    /// The id is outside the session's block.
    NotReserved(String),
    /// The request is wrong.
    Request(CreateError),
}

impl CreateFailed {
    fn into_propose(self, step: usize) -> ProposeError {
        match self {
            CreateFailed::NotReserved(id) => ProposeError::IdNotReserved { id },
            CreateFailed::Request(error) => ProposeError::Command {
                step,
                source: error.into(),
            },
        }
    }
}

/// The [`NewRecord`] of a `create` step. A numbered kind's id must lie in the session's block;
/// without an id it takes the next number of the block, which is never handed out again.
fn create(
    workspace: &Workspace,
    file: &mut SessionFile,
    kind: &str,
    id: Option<&str>,
    fields: &Map<String, Value>,
    body: Option<&str>,
) -> Result<Box<dyn Command>, CreateFailed> {
    let spec = workspace.registry().kind(kind).ok_or_else(|| {
        CreateFailed::Request(CreateError::UnknownKind {
            kind: kind.to_owned(),
        })
    })?;
    let prefix = spec
        .id
        .number_prefix()
        .map(|prefix| prefix.trim_end_matches('-').to_owned());
    let id = match (id, prefix) {
        (Some(id), Some(prefix)) if !in_block(file, &prefix, id) => {
            return Err(CreateFailed::NotReserved(id.to_owned()));
        }
        (Some(id), _) => id.to_owned(),
        (None, Some(prefix)) => next_in_block(file, &prefix)
            .ok_or_else(|| CreateFailed::NotReserved(format!("{prefix}-")))?,
        (None, None) => {
            return Err(CreateFailed::Request(CreateError::NeedsId {
                kind: kind.to_owned(),
            }));
        }
    };
    let fields = fields
        .iter()
        .map(|(key, value)| {
            raw_value(value)
                .map(|value| (key.clone(), value))
                .map_err(|message| {
                    CreateFailed::Request(CreateError::Value {
                        field: key.clone(),
                        message,
                    })
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Box::new(NewRecord {
        request: RecordRequest {
            kind: kind.to_owned(),
            id: Some(id),
            title: None,
            fields,
            body: body.map(str::to_owned),
        },
        ids: IdSource::Given,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn null_removes_a_field() -> Result<(), Box<dyn std::error::Error>> {
        let mut fields = Map::new();
        fields.insert("gate".to_owned(), Value::Null);
        fields.insert("title".to_owned(), Value::String("t".to_owned()));
        let ops = patch_ops(&fields)?;
        assert!(matches!(&ops[0], PatchOp::Remove { key } if key == "gate"));
        assert!(matches!(&ops[1], PatchOp::Set { key, .. } if key == "title"));
        let mut nested = Map::new();
        nested.insert("x".to_owned(), serde_json::json!([[1]]));
        assert!(patch_ops(&nested).is_err());
        Ok(())
    }
}
