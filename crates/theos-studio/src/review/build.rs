//! Turns the commit of an entry into a [`ContentEntry`]: its files named by record and its
//! significance against the human's `HEAD`.

use std::path::PathBuf;

use theos_content::KindRegistry;
use theos_vcs::range::{RangeCommit, RangeFile};
use theos_vcs::read::{Content, Version, read};
use theos_vcs::status::Change;
use theos_vcs::{Folding, Git, repo};

use super::entries::{ContentEntry, EntryRecord, EntryState};
use super::error::ReviewError;
use super::significance;
use crate::changes::named::named;
use crate::propose::Touch;
use crate::propose::touch::Fields;
use crate::repo_path::project_path;
use crate::top::repo_top;
use crate::workspace::Workspace;

/// The repository of a project: what reads the versions of its files.
pub(super) struct Reader<'a> {
    git: &'a Git,
    pub(super) top: PathBuf,
    place: String,
    folding: Folding,
    registry: &'a KindRegistry,
}

/// What one file of the commit reads as: its record, its touch and whether it was renamed.
struct Seen {
    record: EntryRecord,
    touch: Touch,
    renamed: bool,
}

impl<'a> Reader<'a> {
    /// The reader of the project of `workspace`.
    pub(super) fn new(workspace: &'a Workspace, git: &'a Git) -> Result<Reader<'a>, ReviewError> {
        let root = workspace.project().root();
        let top = repo_top(git, root)?;
        Ok(Reader {
            git,
            place: repo::place(&top, root)?,
            folding: Folding::read(git, &top)?,
            registry: workspace.registry(),
            top,
        })
    }

    /// The entry `id` of `session` made by `commit`, in `state`.
    pub(super) fn entry(
        &self,
        session: &str,
        id: &str,
        commit: &RangeCommit,
        state: EntryState,
    ) -> Result<ContentEntry, ReviewError> {
        let mut seen = Vec::new();
        for file in &commit.files {
            seen.extend(self.see(&commit.id, file)?);
        }
        let touches: Vec<Touch> = seen.iter().map(|s| s.touch.clone()).collect();
        let renamed = seen.iter().any(|s| s.renamed);
        Ok(ContentEntry {
            id: id.to_owned(),
            session: session.to_owned(),
            commit: commit.id.clone(),
            summary: commit.subject.clone(),
            significance: significance(self.registry, &touches, renamed),
            records: seen.into_iter().map(|s| s.record).collect(),
            state,
        })
    }

    /// One file of the commit `commit`, `None` when it lies outside the project. "Before" is
    /// the file on the human's `HEAD` (at its old path for a rename), "after" the file in the
    /// commit.
    fn see(&self, commit: &str, file: &RangeFile) -> Result<Option<Seen>, ReviewError> {
        let Some(path) = project_path(self.folding, &self.place, &file.path) else {
            return Ok(None);
        };
        let from = file.from.as_ref().unwrap_or(&file.path);
        let before = self.bytes(Version::Head, from)?;
        let after = self.bytes(Version::Rev(commit), &file.path)?;
        let newest = after.as_deref().or(before.as_deref());
        let name = newest.and_then(|bytes| named(&path, bytes, self.registry));
        let status = newest
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .and_then(|text| Fields::of(text).get("status").map(str::to_owned));
        let text = |bytes: Option<Vec<u8>>| bytes.map(|b| String::from_utf8_lossy(&b).into_owned());
        Ok(Some(Seen {
            record: EntryRecord {
                id: name.as_ref().map(|n| n.id.clone()),
                path: path.clone(),
                change: change_word(file.change).to_owned(),
                kind: name.as_ref().map(|n| n.kind.clone()),
                title: name.and_then(|n| n.title),
                status,
            },
            touch: Touch {
                path,
                before: text(before),
                after: text(after),
            },
            renamed: file.change == Change::Renamed,
        }))
    }

    /// The bytes of the file at `version`; `None` when the version holds no regular file there.
    fn bytes(&self, version: Version<'_>, path: &[u8]) -> Result<Option<Vec<u8>>, ReviewError> {
        Ok(match read(self.git, &self.top, version, path)? {
            Content::File(bytes) => Some(bytes),
            _ => None,
        })
    }
}

/// The word of a change.
fn change_word(change: Change) -> &'static str {
    match change {
        Change::Added => "added",
        Change::Deleted => "deleted",
        Change::Renamed => "renamed",
        Change::Copied => "copied",
        Change::TypeChanged => "type_changed",
        _ => "modified",
    }
}
