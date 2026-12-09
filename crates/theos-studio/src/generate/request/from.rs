//! The `from` version of a request: its outputs in the binaries folder, hash-checked before
//! anything is sent or read (P09 §5.6, `docs/specs/data-model.md` §10).

use std::collections::BTreeMap;
use std::io;
use std::path::{Component, Path, PathBuf};

use theos_content::yaml::{EntryValue, Value};

use super::read_by_id;
use crate::Workspace;
use crate::generate::GenError;
use crate::generate::keep::{HASH_MARK, hash_file};

/// The role of the output sent as the source when a version has one.
const PACKAGE: &str = "package";

/// How the `from` version of a run relates to the run's parent (`docs/generators.md` §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FromKind {
    /// A version of the parent itself: a refinement or a re-run. A keep writes it as `from`.
    SameRecord,
    /// A version of another map, for a child map (a settlement inside a region, an interior
    /// inside a ruin) whose recipe has a `feature` input. A keep writes it as `frame.parent`.
    ParentMap,
}

/// A version record: its kind and the record it belongs to (its `map` or `concept` field).
pub(crate) struct VersionOwner {
    /// The record kind, `map-version` or `concept-version`.
    pub(crate) kind: String,
    /// The id the version belongs to, when it names one.
    pub(crate) owner: Option<String>,
}

/// The kind and owner of the version `id` of `workspace`.
///
/// # Errors
/// [`GenError::Refused`] when there is no record `id` or it is no version record;
/// [`GenError::Failed`] when it cannot be read.
pub(crate) fn version_owner(workspace: &Workspace, id: &str) -> Result<VersionOwner, GenError> {
    let (record, kind) = read_by_id(workspace, id)?;
    version_owner_of(&record, kind, id)
}

fn version_owner_of(
    record: &theos_content::Record,
    kind: String,
    id: &str,
) -> Result<VersionOwner, GenError> {
    if !kind.ends_with("-version") {
        return Err(GenError::Refused(format!("{id} is not a version record")));
    }
    let front = record
        .front_matter()
        .map_err(|e| GenError::Failed(format!("{id}: {e}")))?;
    let text_of = |key: &str| {
        front.get(key).and_then(|field| match &field.value {
            Value::Scalar(scalar) => Some(scalar.as_text().to_owned()),
            _ => None,
        })
    };
    let owner = text_of("map").or_else(|| text_of("concept"));
    Ok(VersionOwner { kind, owner })
}

/// A version record of the caller's workspace and where its outputs are.
#[derive(Debug, Clone)]
pub struct FromVersion {
    id: String,
    root: PathBuf,
    kind: FromKind,
    /// Role to (path in the binaries folder, hex hash).
    outputs: BTreeMap<String, (String, String)>,
}

impl FromVersion {
    /// Reads the version `id` from `workspace`. With a `parent`, the version must belong to it,
    /// unless the parent is a map, the version a version of another map and `child_source` holds
    /// (the recipe has a `feature` input): then it is a child map's source
    /// ([`FromKind::ParentMap`]).
    pub(super) fn resolve(
        workspace: &Workspace,
        binaries: Option<&Path>,
        id: &str,
        parent: Option<&str>,
        child_source: bool,
    ) -> Result<FromVersion, GenError> {
        let root = binaries
            .ok_or_else(|| GenError::Refused("`from` needs a binaries folder, none is set".into()))?
            .to_path_buf();
        let (record, kind) = read_by_id(workspace, id)?;
        let version = version_owner_of(&record, kind, id)?;
        let front = record
            .front_matter()
            .map_err(|e| GenError::Failed(format!("{id}: {e}")))?;
        let kind = match parent {
            Some(parent) if version.owner.as_deref() != Some(parent) => {
                let (_, parent_kind) = read_by_id(workspace, parent)?;
                if parent_kind == "map" && version.kind == "map-version" && child_source {
                    FromKind::ParentMap
                } else {
                    return Err(GenError::Refused(format!(
                        "version {id} does not belong to {parent}; only a map run whose recipe \
                         has a `feature` input (a child map) may start from another map's version"
                    )));
                }
            }
            _ => FromKind::SameRecord,
        };
        let mut outputs = BTreeMap::new();
        if let Some(Value::Map(map)) = front.get("outputs").map(|f| &f.value) {
            for entry in &map.entries {
                let EntryValue::Scalar(scalar) = &entry.value else {
                    continue;
                };
                if let Some((path, hash)) = scalar.as_text().rsplit_once(HASH_MARK) {
                    outputs.insert(entry.key.clone(), (path.to_owned(), hash.to_owned()));
                }
            }
        }
        Ok(FromVersion {
            id: id.to_owned(),
            root,
            kind,
            outputs,
        })
    }

    /// The id of the version.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// How the version relates to the run's parent.
    #[must_use]
    pub fn kind(&self) -> FromKind {
        self.kind
    }

    /// The file sent to the generator as its source: the `package` output, else the only output.
    /// Its hash is checked first.
    ///
    /// # Errors
    /// [`GenError::Refused`] when the version has no output, or several and no `package`, or the
    /// file is missing or has another hash.
    pub fn source_path(&self) -> Result<PathBuf, GenError> {
        let role = if self.outputs.contains_key(PACKAGE) {
            PACKAGE
        } else {
            let mut roles = self.outputs.keys();
            match (roles.next(), roles.next()) {
                (Some(only), None) => only,
                (None, _) => {
                    return Err(GenError::Refused(format!(
                        "version {} has no outputs to start from",
                        self.id
                    )));
                }
                _ => {
                    let roles: Vec<&str> = self.outputs.keys().map(String::as_str).collect();
                    return Err(GenError::Refused(format!(
                        "version {} has several outputs ({}) and no `{PACKAGE}`",
                        self.id,
                        roles.join(", ")
                    )));
                }
            }
        };
        self.verified(role)
    }

    /// The bytes of the output `role`, after its hash was checked; `None` when the version has
    /// no such output.
    ///
    /// # Errors
    /// [`GenError::Refused`] when the file is missing or has another hash.
    pub fn read_output(&self, role: &str) -> Result<Option<Vec<u8>>, GenError> {
        if !self.outputs.contains_key(role) {
            return Ok(None);
        }
        let path = self.verified(role)?;
        std::fs::read(&path)
            .map(Some)
            .map_err(|source| GenError::Io { path, source })
    }

    /// The path of the output `role` in the binaries folder, once its hash matches.
    fn verified(&self, role: &str) -> Result<PathBuf, GenError> {
        let Some((relative, hash)) = self.outputs.get(role) else {
            return Err(GenError::Refused(format!(
                "version {} has no `{role}` output",
                self.id
            )));
        };
        let leaves = Path::new(relative)
            .components()
            .any(|c| !matches!(c, Component::Normal(_)));
        if leaves {
            return Err(GenError::Refused(format!(
                "{relative} is not a path inside the binaries folder"
            )));
        }
        let path = relative
            .split('/')
            .fold(self.root.clone(), |path, part| path.join(part));
        match hash_file(&path) {
            Ok(found) if found == *hash => Ok(path),
            Ok(_) => Err(GenError::Refused(format!(
                "the hash of {relative} differs from the one version {} records",
                self.id
            ))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(GenError::Refused(format!(
                "{relative} of version {} is not in the binaries folder",
                self.id
            ))),
            Err(source) => Err(GenError::Io { path, source }),
        }
    }
}
