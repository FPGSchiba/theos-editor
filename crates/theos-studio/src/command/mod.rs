//! The command layer: the one place that changes a project, behind the repo lock.
//!
//! A [`Command`] builds a [`Plan`]: the files it changes, as the bytes before and after.
//! [`Workspace::run`](crate::Workspace::run) takes it through the pipeline: the repo lock, the
//! preview, the verdict, the write, the reindex and the [`Route`]'s finish. A new command is one
//! module: its `mod` line and one `pub use` here; the crate root re-exports this module whole.

mod base;
mod boundary;
mod create;
mod delete;
mod discard;
mod edit;
mod error;
#[cfg(test)]
mod failing_ops;
mod files;
mod journal;
mod patch;
mod path;
mod pipeline;
mod rename;
mod route;
mod run;
pub(crate) mod state;
mod undo;
mod verdict;
mod write;

use std::collections::BTreeMap;
use std::path::Path;

use theos_content::text::normalize;
use theos_content::{Index, KindRegistry};

pub use base::Base;
pub use create::Create;
pub use delete::Delete;
pub use discard::Discard;
pub use edit::Edit;
pub use error::CommandError;
pub use journal::{EntryId, EntrySummary, Scope};
pub use patch::Patch;
pub use pipeline::Outcome;
pub use rename::Rename;
pub use route::{Applied, HumanRoute, Route};
pub use write::Write;

pub(crate) use journal::Side;
pub(crate) use path::{normal_path, project_path};

/// A change to a project, planned before anything is written.
pub trait Command {
    /// The line shown in the undo list and the log.
    fn label(&self) -> String;
    /// What the index must have fresh before [`Command::plan`] runs.
    fn reads(&self) -> Reads;
    /// The files this command changes, read from the workspace as it is now. A plan spells each
    /// folder its changes share the same way in all of them: two new folders that differ only in
    /// case land in one folder on a case-insensitive disk (ruling R26).
    ///
    /// # Errors
    ///
    /// A [`CommandError`] naming why the command cannot be planned; nothing was changed.
    fn plan(&self, ctx: &PlanContext<'_>) -> Result<Plan, CommandError>;
    /// Whether the command restores a state the user asked for, such as a discard bringing back
    /// the index's version: then no count of the verdict refuses it. Its new errors are reported
    /// in [`Outcome::introduced`] but do not block; every other check of the pipeline (paths,
    /// boundary, bases, records kept by a move) stays. The default judges.
    fn restores(&self) -> bool {
        false
    }
}

/// What the index must have fresh before a command plans.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reads {
    /// These project-relative paths.
    Paths(Vec<String>),
    /// Every record.
    Everything,
}

/// What a command reads while it plans.
pub struct PlanContext<'a> {
    root: &'a Path,
    index: &'a Index,
    registry: &'a KindRegistry,
}

impl<'a> PlanContext<'a> {
    /// The context of a plan on the project folder `root`, its index and its registry.
    pub(crate) fn new(root: &'a Path, index: &'a Index, registry: &'a KindRegistry) -> Self {
        PlanContext {
            root,
            index,
            registry,
        }
    }

    /// The project folder.
    #[must_use]
    pub fn root(&self) -> &Path {
        self.root
    }

    /// The index.
    #[must_use]
    pub fn index(&self) -> &Index {
        self.index
    }

    /// The editor-part registry.
    #[must_use]
    pub fn registry(&self) -> &KindRegistry {
        self.registry
    }

    /// The bytes of a project file, `None` when it is absent; the path is checked first.
    ///
    /// # Errors
    ///
    /// [`CommandError::Path`] for a path outside the rules, [`CommandError::Read`] when the file
    /// exists but cannot be read.
    pub fn read(&self, path: &str) -> Result<Option<Vec<u8>>, CommandError> {
        read_file(self.root, path)
    }

    /// The bytes of the file `path` when they hash to `base`.
    ///
    /// # Errors
    ///
    /// [`CommandError::NotFound`] when the file is absent, [`CommandError::Stale`] when its bytes
    /// differ from what the caller saw, else as [`PlanContext::read`].
    pub(crate) fn read_based(&self, path: &str, base: &Base) -> Result<Vec<u8>, CommandError> {
        let Some(bytes) = self.read(path)? else {
            return Err(CommandError::NotFound {
                what: path.to_owned(),
            });
        };
        if Base::of(&bytes) == *base {
            Ok(bytes)
        } else {
            Err(CommandError::Stale {
                path: path.to_owned(),
            })
        }
    }
}

/// The bytes of the project file `path` under `root`, `None` when it is absent; the path is
/// checked first.
///
/// # Errors
///
/// [`CommandError::Path`] for a path outside the rules, [`CommandError::Read`] when the file
/// exists but cannot be read.
pub(crate) fn read_file(root: &Path, path: &str) -> Result<Option<Vec<u8>>, CommandError> {
    let path = project_path(path)?;
    match std::fs::read(root.join(&path)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(CommandError::read_io(path, source)),
    }
}

/// One file a command changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChange {
    /// Project-relative, with `/`. A folder that several changes of a plan share is spelled the
    /// same way in all of them: two new folders that differ only in case land in one folder on a
    /// case-insensitive disk (ruling R26).
    pub path: String,
    /// The bytes the file has now; `None` when it does not exist.
    pub before: Option<Vec<u8>>,
    /// The bytes it will have; `None` when it is deleted.
    pub after: Option<Vec<u8>>,
}

impl FileChange {
    /// Whether this is a real change: the file has other bytes after it than before. The plan,
    /// the write and the journal entry all go by this one definition.
    #[must_use]
    pub fn is_real(&self) -> bool {
        self.before != self.after
    }
}

/// The files a command changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// The changes, in the order they are written.
    pub changes: Vec<FileChange>,
    /// Old path to new path, for the files a command moved.
    pub moved: BTreeMap<String, String>,
}

impl Plan {
    /// The plan that gives the file `path`, which holds `before`, the text `after` with LF line
    /// ends. It is empty when that is the text the file holds, line ends aside: a command that
    /// leaves the text as it is writes nothing, also to a CRLF record (P02's `was_normalized`).
    pub(crate) fn text(path: String, before: Vec<u8>, after: &str) -> Plan {
        let after = normalize(after).0;
        let unchanged =
            std::str::from_utf8(&before).is_ok_and(|current| normalize(current).0 == after);
        if unchanged {
            return Plan::default();
        }
        Plan {
            changes: vec![FileChange {
                path,
                before: Some(before),
                after: Some(after.into_owned().into_bytes()),
            }],
            ..Plan::default()
        }
    }

    /// Whether the plan changes nothing: it has no real change ([`FileChange::is_real`]).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        !self.changes.iter().any(FileChange::is_real)
    }

    /// The real changes of the plan ([`FileChange::is_real`]), in plan order.
    pub fn real_changes(&self) -> impl Iterator<Item = &FileChange> {
        self.changes.iter().filter(|change| change.is_real())
    }

    /// The paths of the changes.
    #[must_use]
    pub fn paths(&self) -> Vec<String> {
        self.changes
            .iter()
            .map(|change| change.path.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{Fixture, TRUTH, TRUTH_PATH, TestResult};

    /// Every command that takes a base plans on the bytes its caller saw: a file whose bytes
    /// differ from the base is stale.
    #[test]
    fn a_base_that_differs_is_stale() -> TestResult {
        let fixture = Fixture::new(&[(TRUTH_PATH, TRUTH.as_bytes())])?;
        let truth = TRUTH_PATH.to_owned();
        let base = Base::of(b"other");
        let write = Write {
            path: truth.clone(),
            base: base.clone(),
            text: TRUTH.to_owned(),
        };
        let edit = Edit {
            path: truth.clone(),
            base: base.clone(),
            edits: Vec::new(),
        };
        let patch = Patch {
            path: truth.clone(),
            base: base.clone(),
            ops: Vec::new(),
        };
        let delete = Delete { path: truth, base };
        for command in [&write as &dyn Command, &edit, &patch, &delete] {
            let result = command.plan(&fixture.ctx());
            assert!(
                matches!(&result, Err(CommandError::Stale { path }) if path == TRUTH_PATH),
                "{}: {result:?}",
                command.label()
            );
        }
        Ok(())
    }
}
