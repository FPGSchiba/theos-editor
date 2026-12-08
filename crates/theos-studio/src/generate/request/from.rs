//! The `from` version of a request: its outputs in the binaries folder, hash-checked before
//! anything is sent or read (P09 §5.6, `docs/specs/data-model.md` §10).

use std::collections::BTreeMap;
use std::io::{self, Read as _};
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};
use theos_content::yaml::{EntryValue, Value};

use super::read_by_id;
use crate::Workspace;
use crate::generate::GenError;

/// The role of the output sent as the source when a version has one.
const PACKAGE: &str = "package";
/// What follows the path in a binary reference.
const HASH_MARK: &str = "@sha256:";

/// A version record of the caller's workspace and where its outputs are.
#[derive(Debug, Clone)]
pub struct FromVersion {
    id: String,
    root: PathBuf,
    /// Role to (path in the binaries folder, hex hash).
    outputs: BTreeMap<String, (String, String)>,
}

impl FromVersion {
    /// Reads the version `id` from `workspace`. With a `parent`, the version must belong to it.
    pub(super) fn resolve(
        workspace: &Workspace,
        binaries: Option<&Path>,
        id: &str,
        parent: Option<&str>,
    ) -> Result<FromVersion, GenError> {
        let root = binaries
            .ok_or_else(|| GenError::Refused("`from` needs a binaries folder, none is set".into()))?
            .to_path_buf();
        let (record, kind) = read_by_id(workspace, id)?;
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
        if let Some(parent) = parent {
            let owner = text_of("map").or_else(|| text_of("concept"));
            if owner.as_deref() != Some(parent) {
                return Err(GenError::Refused(format!(
                    "version {id} does not belong to {parent}"
                )));
            }
        }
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
            outputs,
        })
    }

    /// The id of the version.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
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

/// The SHA-256 of a file as lower-case hex, read in a stream.
fn hash_file(path: &Path) -> io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        hasher.update(&chunk[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .flat_map(|byte| [byte >> 4, byte & 0xf])
        .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
        .collect())
}
