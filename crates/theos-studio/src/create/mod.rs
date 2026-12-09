//! `theos new`: a record of a kind from its template or a skeleton, judged against the canon rules
//! and written only when it introduces no error (spec §5.9). The record is written by P06's
//! [`Create`](crate::Create) command, so the command layer's lock, verdict and write apply.

mod draft;
mod new_record;
mod next_id;

use theos_content::{Finding, IndexError};

pub use draft::{Drafted, draft, raw_value};
pub use new_record::{IdSource, NewRecord, RecordRequest};
pub use next_id::next_version_number;

use crate::CommandError;
use crate::command::{Command, HumanRoute, Plan, PlanContext, Reads, Route};
use crate::error::StudioError;
use crate::workspace::Workspace;
pub(crate) use draft::patched;
use draft::read_value;
use std::cell::RefCell;

/// What `theos new` was asked for.
#[derive(Clone, Copy, Debug)]
pub struct NewRequest<'a> {
    /// The kind of the new record.
    pub kind: &'a str,
    /// The id; for a numbered kind, the next number when it is `None`.
    pub id: Option<&'a str>,
    /// The title, replacing the template's.
    pub title: Option<&'a str>,
    /// Fields to set, as `(field, value)`; a value is read as front matter reads it.
    pub set: &'a [(String, String)],
}

/// The result of [`create`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Created {
    /// The project-relative path of the record, with `/`.
    pub path: String,
    /// The id of the record.
    pub id: String,
    /// The findings the new record leaves on everything it touches.
    pub findings: Vec<Finding>,
    /// The errors the new record introduces; the file is not written when there are any.
    pub introduced: Vec<Finding>,
}

impl Created {
    /// Whether the file was written: the record introduces no error.
    #[must_use]
    pub fn written(&self) -> bool {
        self.introduced.is_empty()
    }
}

/// Why no record was made.
#[non_exhaustive]
#[derive(Debug, thiserror::Error)]
pub enum CreateError {
    /// The id does not match the id rule of the kind.
    #[error("`{id}` is not an id of a {kind}: it must be {says}")]
    IdDoesNotFit {
        /// The kind.
        kind: String,
        /// The id.
        id: String,
        /// The rule in plain words.
        says: String,
    },
    /// No id was given and the kind is not numbered.
    #[error("a {kind} has no number to count on; give an id")]
    NeedsId {
        /// The kind.
        kind: String,
    },
    /// The kind has no such field.
    #[error("a {kind} has no field `{field}`")]
    UnknownField {
        /// The kind.
        kind: String,
        /// The field.
        field: String,
    },
    /// The field is not the request's to set.
    #[error("`{field}` cannot be set: the id is the argument of the command and the kind is fixed")]
    ReservedField {
        /// The field.
        field: String,
    },
    /// A value cannot be written as the field.
    #[error("{field}: {message}")]
    Value {
        /// The field.
        field: String,
        /// What is wrong.
        message: String,
    },
    /// The template of the kind cannot be used.
    #[error("{path}: {message}")]
    Template {
        /// The template, project-relative.
        path: String,
        /// What is wrong.
        message: String,
    },
    /// The kind goes under a parent and the record does not name one.
    #[error("give the parent with --set {field}=<id>")]
    NoParent {
        /// The field that names the parent.
        field: String,
    },
    /// The parent is not in the index.
    #[error("there is no record `{id}` to place it under")]
    ParentMissing {
        /// The parent's id.
        id: String,
    },
    /// The kind is not in the registry.
    #[error("there is no kind `{kind}`")]
    UnknownKind {
        /// The kind.
        kind: String,
    },
    /// The index failed.
    #[error(transparent)]
    Index(#[from] IndexError),
    /// The session registry cannot be read, so the reserved ids are unknown.
    #[error(transparent)]
    Reserved(#[from] crate::session::SessionError),
    /// The file exists; a record is never replaced.
    #[error("`{path}` exists already; `theos new` never replaces a file")]
    Exists {
        /// The project-relative path.
        path: String,
    },
}

/// Makes a record of `request.kind` and runs [`NewRecord`] with it through [`Workspace::run`]:
/// behind the repo lock, the id picked in its plan, judged by the command layer's verdict, and
/// written unless it introduces an error. Nothing is written when [`Created::written`] is false.
///
/// # Errors
///
/// [`StudioError::UnknownKind`] for an unknown kind; a [`CreateError`] when the request or the
/// template is wrong, the parent is missing or the file exists (reported before any verdict);
/// [`StudioError::Command`] when the command layer fails otherwise, for example when the repo
/// lock stays taken or the file cannot be written; otherwise the index failed.
pub fn create(workspace: &mut Workspace, request: &NewRequest<'_>) -> Result<Created, StudioError> {
    if workspace.registry().kind(request.kind).is_none() {
        return Err(StudioError::unknown_kind(
            workspace.registry(),
            request.kind,
        ));
    }
    let fields = request
        .set
        .iter()
        .map(|(key, value)| Ok((key.clone(), read_value(key, value)?)))
        .collect::<Result<Vec<_>, CreateError>>()?;
    let command = NewRecord {
        request: RecordRequest {
            kind: request.kind.to_owned(),
            id: request.id.map(str::to_owned),
            title: request.title.map(str::to_owned),
            fields,
            body: None,
        },
        ids: if request.id.is_some() {
            IdSource::Given
        } else {
            IdSource::NextFree
        },
    };
    run_new(workspace, command, None, &mut HumanRoute)
}

/// Runs `command` through [`Workspace::run_with`] on `route`, as [`create`] does: the result says
/// which record was drafted and, when it introduces errors, which ones refused it. With
/// `expected`, a plan that picks another id fails before anything is written.
///
/// # Errors
///
/// As [`create`], after the request was turned into the command; [`StudioError::Generate`]
/// when the plan picked another id than `expected`.
pub(crate) fn run_new(
    workspace: &mut Workspace,
    command: NewRecord,
    expected: Option<&str>,
    route: &mut dyn Route,
) -> Result<Created, StudioError> {
    let seen = Seen {
        command,
        expected: expected.map(str::to_owned),
        drafted: RefCell::new(None),
    };
    let result = workspace.run_with(&seen, route).map_err(plan_error);
    let Some(Drafted { path, id, .. }) = seen.drafted.take() else {
        return Err(match result {
            Err(error) => error,
            Ok(_) => CommandError::NotFound {
                what: "the drafted record".to_owned(),
            }
            .into(),
        });
    };
    match result {
        Ok(outcome) => Ok(Created {
            path,
            id,
            findings: outcome.findings,
            introduced: Vec::new(),
        }),
        // Ruling L27: `introduced` holds only the errors that refused the record; new warnings
        // stay in `findings`.
        Err(StudioError::Command(error)) => match *error {
            CommandError::Rejected { blocking, findings } => Ok(Created {
                path,
                id,
                findings,
                introduced: blocking,
            }),
            other => Err(other.into()),
        },
        Err(other) => Err(other),
    }
}

/// The studio error of a failed run: `Create` plans before the preview, so an existing file or a
/// bad request is reported before any verdict, as a [`CreateError`].
fn plan_error(error: CommandError) -> StudioError {
    match error {
        CommandError::Exists { path } => CreateError::Exists { path }.into(),
        CommandError::Create(error) => error.into(),
        other => other.into(),
    }
}

/// A [`NewRecord`] that remembers which record its last plan drafted, for [`create`]'s result,
/// and fails a plan whose id is not the expected one.
struct Seen {
    command: NewRecord,
    expected: Option<String>,
    drafted: RefCell<Option<Drafted>>,
}

impl Command for Seen {
    fn label(&self) -> String {
        self.command.label()
    }

    fn reads(&self) -> Reads {
        self.command.reads()
    }

    fn plan(&self, ctx: &PlanContext<'_>) -> Result<Plan, CommandError> {
        let (drafted, plan) = self.command.plan_drafted(ctx)?;
        if let Some(expected) = self.expected.as_deref().filter(|e| *e != drafted.id) {
            return Err(CommandError::Studio(StudioError::Generate {
                message: format!(
                    "the new record would be {} instead of {expected}, which another writer took \
                     meanwhile; try again",
                    drafted.id
                ),
            }));
        }
        *self.drafted.borrow_mut() = Some(drafted);
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use theos_content::yaml::RawValue;

    use super::*;
    use crate::test_support::{Fixture, TestResult};

    // AC: CE-29.2
    /// A plan that picks another id than the expected one fails before anything is written.
    #[test]
    fn a_plan_that_picks_another_id_writes_nothing() -> TestResult {
        let mut fixture = Fixture::new(&[])?;
        let command = NewRecord {
            request: RecordRequest {
                kind: "truth".to_owned(),
                id: None,
                title: None,
                fields: vec![("target".to_owned(), RawValue::Text("confirmed".to_owned()))],
                body: None,
            },
            ids: IdSource::NextFree,
        };
        let (drafted, _) = command.plan_drafted(&fixture.ctx())?;
        let result = run_new(
            fixture.workspace_mut(),
            command,
            Some("T-999"),
            &mut HumanRoute,
        );
        assert!(
            matches!(&result, Err(StudioError::Generate { message }) if message.contains("T-001")),
            "{result:?}"
        );
        assert_eq!(fixture.workspace().index().record("T-001")?, Vec::new());
        assert!(
            !fixture.root().join(&drafted.path).exists(),
            "{}",
            drafted.path
        );
        assert_eq!(fixture.workspace().undo_entries(), []);
        Ok(())
    }
}
