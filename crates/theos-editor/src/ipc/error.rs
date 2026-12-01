//! The error every command returns, as the UI sees it.

use std::path::Path;

use serde::Serialize;
use theos_content::{IndexError, ProjectError, ReadError};
use theos_studio::new_project::NewProjectError;
use theos_studio::settings::SettingsError;
use theos_studio::{CommandError, StudioError};

use super::record_views;
use super::views::Finding;

/// Why a command failed. It is serialised flat as `{ "kind": …, "message": … }`: `kind` is the
/// variant in `snake_case` and `message` its text, which names the path or id. The UI shows the
/// message, never a stack.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize)]
#[serde(into = "wire::IpcError")]
pub enum IpcError {
    /// The command needs an open project, and none is open.
    #[error("no project is open")]
    NoProject,
    /// The folder is not a content project, or its `theos.toml` cannot be read.
    #[error("{message}")]
    NotAProject {
        /// The folder.
        path: String,
        /// What is wrong and what to do, as the studio says it, naming the folder.
        message: String,
    },
    /// No record has the id.
    #[error("no record has the id `{id}`")]
    NotFound {
        /// The id asked for.
        id: String,
    },
    /// The index failed.
    #[error("{message}")]
    Index {
        /// The studio's message.
        message: String,
    },
    /// A file or folder could not be read or written.
    #[error("{path}: {message}")]
    Io {
        /// The file or folder.
        path: String,
        /// What went wrong.
        message: String,
    },
    /// The project's kind needs the engine extension, which is not built (CE-38.4).
    #[error("{message}")]
    NeedsEngine {
        /// The project's `kind`, `game` or `tool`.
        kind: String,
        /// What is wrong, naming the folder.
        message: String,
    },
    /// A new project or an adoption was refused or failed.
    #[error("{message}")]
    NewProject {
        /// The studio's message.
        message: String,
    },
    /// A setting was refused or its file could not be used.
    #[error("{message}")]
    Setting {
        /// The setting's key; empty when the failure belongs to no one setting.
        key: String,
        /// The studio's message.
        message: String,
    },
    /// The credential store failed.
    #[error("{message}")]
    Secret {
        /// The studio's message.
        message: String,
    },
    /// The file changed on disk since it was read.
    #[error("`{path}` changed on disk since it was read; reload it")]
    Stale {
        /// The file.
        path: String,
    },
    /// The save would introduce errors; the record was not written.
    #[error("the change would introduce errors; fix them first")]
    Rejected {
        /// The errors the save would introduce.
        blocking: Vec<Finding>,
        /// Every finding of the record after the change.
        findings: Vec<Finding>,
    },
    /// The file changed after the command that undo or redo would play back.
    #[error(
        "`{path}` changed after that command; undoing or redoing it would overwrite the later change"
    )]
    Changed {
        /// The file.
        path: String,
    },
    /// Undo with nothing to take back.
    #[error("there is nothing to undo")]
    NothingToUndo,
    /// Redo with nothing taken back.
    #[error("there is nothing to redo")]
    NothingToRedo,
    /// A change of fields does not apply to the text.
    #[error("{message}")]
    Patch {
        /// What the studio says.
        message: String,
    },
    /// The file is gone.
    #[error("`{path}` does not exist any more")]
    Deleted {
        /// The file.
        path: String,
    },
}

/// The shape the UI receives, which the bindings type.
pub mod wire {
    use serde::Serialize;

    /// A failed command: what kind of failure, and the text to show.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
    pub struct IpcError {
        /// What kind of failure.
        pub kind: IpcErrorKind,
        /// The text to show, naming the path or id.
        pub message: String,
        /// The errors a rejected save would introduce; `null` for every other kind.
        pub findings: Option<Vec<crate::ipc::views::Finding>>,
    }

    /// The kinds of [`IpcError`], one per variant of [`crate::IpcError`].
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, specta::Type)]
    #[serde(rename_all = "snake_case")]
    pub enum IpcErrorKind {
        /// See [`crate::IpcError::NoProject`].
        NoProject,
        /// See [`crate::IpcError::NotAProject`].
        NotAProject,
        /// See [`crate::IpcError::NotFound`].
        NotFound,
        /// See [`crate::IpcError::Index`].
        Index,
        /// See [`crate::IpcError::Io`].
        Io,
        /// See [`crate::IpcError::NeedsEngine`].
        NeedsEngine,
        /// See [`crate::IpcError::NewProject`].
        NewProject,
        /// See [`crate::IpcError::Setting`].
        Setting,
        /// See [`crate::IpcError::Secret`].
        Secret,
        /// See [`crate::IpcError::Stale`].
        Stale,
        /// See [`crate::IpcError::Rejected`].
        Rejected,
        /// See [`crate::IpcError::Changed`].
        Changed,
        /// See [`crate::IpcError::NothingToUndo`].
        NothingToUndo,
        /// See [`crate::IpcError::NothingToRedo`].
        NothingToRedo,
        /// See [`crate::IpcError::Patch`].
        Patch,
        /// See [`crate::IpcError::Deleted`].
        Deleted,
    }
}

impl IpcError {
    /// The kind of the error.
    #[must_use]
    pub fn kind(&self) -> wire::IpcErrorKind {
        match self {
            IpcError::NoProject => wire::IpcErrorKind::NoProject,
            IpcError::NotAProject { .. } => wire::IpcErrorKind::NotAProject,
            IpcError::NotFound { .. } => wire::IpcErrorKind::NotFound,
            IpcError::Index { .. } => wire::IpcErrorKind::Index,
            IpcError::Io { .. } => wire::IpcErrorKind::Io,
            IpcError::NeedsEngine { .. } => wire::IpcErrorKind::NeedsEngine,
            IpcError::NewProject { .. } => wire::IpcErrorKind::NewProject,
            IpcError::Setting { .. } => wire::IpcErrorKind::Setting,
            IpcError::Secret { .. } => wire::IpcErrorKind::Secret,
            IpcError::Stale { .. } => wire::IpcErrorKind::Stale,
            IpcError::Rejected { .. } => wire::IpcErrorKind::Rejected,
            IpcError::Changed { .. } => wire::IpcErrorKind::Changed,
            IpcError::NothingToUndo => wire::IpcErrorKind::NothingToUndo,
            IpcError::NothingToRedo => wire::IpcErrorKind::NothingToRedo,
            IpcError::Patch { .. } => wire::IpcErrorKind::Patch,
            IpcError::Deleted { .. } => wire::IpcErrorKind::Deleted,
        }
    }

    /// The error of opening the project in `path`.
    #[must_use]
    pub fn opening(path: &Path, error: StudioError) -> IpcError {
        match error {
            StudioError::Project(error) => IpcError::not_a_project(path, &error),
            other => IpcError::from(other),
        }
    }

    fn not_a_project(path: &Path, error: &ProjectError) -> IpcError {
        match error {
            ProjectError::Io { path, source } => IpcError::Io {
                path: path.display().to_string(),
                message: source.to_string(),
            },
            other => IpcError::NotAProject {
                path: path.display().to_string(),
                message: naming(path, &other.to_string()),
            },
        }
    }
}

/// `message`, prefixed with `path` unless it names it already.
fn naming(path: &Path, message: &str) -> String {
    let path = path.display().to_string();
    if message.contains(&path) {
        message.to_owned()
    } else {
        format!("{path}: {message}")
    }
}

/// The bindings type an error as what it serialises to, [`wire::IpcError`], under that one name.
impl specta::Type for IpcError {
    fn definition(types: &mut specta::Types) -> specta::datatype::DataType {
        wire::IpcError::definition(types)
    }
}

impl From<IpcError> for wire::IpcError {
    fn from(error: IpcError) -> wire::IpcError {
        let findings = match &error {
            IpcError::Rejected { blocking, .. } => Some(blocking.clone()),
            _ => None,
        };
        wire::IpcError {
            kind: error.kind(),
            message: error.to_string(),
            findings,
        }
    }
}

impl From<StudioError> for IpcError {
    fn from(error: StudioError) -> IpcError {
        match error {
            StudioError::Io { path, source } => IpcError::Io {
                path: path.display().to_string(),
                message: source.to_string(),
            },
            StudioError::Read { path, source } => IpcError::Io {
                path: path.display().to_string(),
                message: match source {
                    // The path is the file's already; its own message would name it twice.
                    ReadError::Io { source, .. } => source.to_string(),
                    other => other.to_string(),
                },
            },
            ref refused @ StudioError::NotAProject { ref start } => IpcError::NotAProject {
                message: refused.to_string(),
                path: start.display().to_string(),
            },
            StudioError::Patch { .. } => IpcError::Patch {
                message: error.to_string(),
            },
            other => IpcError::Index {
                message: other.to_string(),
            },
        }
    }
}

impl From<CommandError> for IpcError {
    fn from(error: CommandError) -> IpcError {
        match error {
            CommandError::Stale { path } => IpcError::Stale { path },
            CommandError::Rejected { blocking, findings } => IpcError::Rejected {
                blocking: blocking.iter().map(record_views::finding).collect(),
                findings: findings.iter().map(record_views::finding).collect(),
            },
            CommandError::Changed { path } => IpcError::Changed { path },
            CommandError::NothingToUndo => IpcError::NothingToUndo,
            CommandError::NothingToRedo => IpcError::NothingToRedo,
            CommandError::NotFound { what } => IpcError::Deleted { path: what },
            CommandError::Read { path, source } => IpcError::from(StudioError::Read {
                path: path.into(),
                source,
            }),
            CommandError::Index(error) => IpcError::from(error),
            CommandError::Studio(error) => IpcError::from(error),
            other => IpcError::Index {
                message: other.to_string(),
            },
        }
    }
}

impl From<NewProjectError> for IpcError {
    fn from(error: NewProjectError) -> IpcError {
        IpcError::NewProject {
            message: error.to_string(),
        }
    }
}

impl From<SettingsError> for IpcError {
    fn from(error: SettingsError) -> IpcError {
        let message = error.to_string();
        match error {
            SettingsError::Command(CommandError::Stale { path }) => IpcError::Stale { path },
            SettingsError::Store { .. } => IpcError::Secret { message },
            SettingsError::NotAllowed { key, .. }
            | SettingsError::Type { key, .. }
            | SettingsError::Unknown { key }
            | SettingsError::Rule { key, .. } => IpcError::Setting { key, message },
            SettingsError::Toml { .. } | SettingsError::Io { .. } | SettingsError::Command(_) => {
                IpcError::Setting {
                    key: String::new(),
                    message,
                }
            }
        }
    }
}

impl From<IndexError> for IpcError {
    fn from(error: IndexError) -> IpcError {
        IpcError::Index {
            message: error.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn every_variant() -> [IpcError; 16] {
        [
            IpcError::NoProject,
            IpcError::NotAProject {
                path: "synthetic".to_owned(),
                message: "`synthetic` is not a content project: it has no theos.toml".to_owned(),
            },
            IpcError::NotFound {
                id: "f04-choir-hall".to_owned(),
            },
            IpcError::Index {
                message: "synthetic index failure".to_owned(),
            },
            IpcError::Io {
                path: "synthetic.md".to_owned(),
                message: "synthetic failure".to_owned(),
            },
            IpcError::NeedsEngine {
                kind: "game".to_owned(),
                message: "synthetic game project needs the engine extension".to_owned(),
            },
            IpcError::NewProject {
                message: "synthetic refusal".to_owned(),
            },
            IpcError::Setting {
                key: "appearance.theme".to_owned(),
                message: "synthetic refusal".to_owned(),
            },
            IpcError::Secret {
                message: "synthetic store failure".to_owned(),
            },
            IpcError::Stale {
                path: "synthetic.md".to_owned(),
            },
            IpcError::Rejected {
                blocking: Vec::new(),
                findings: Vec::new(),
            },
            IpcError::Changed {
                path: "synthetic.md".to_owned(),
            },
            IpcError::NothingToUndo,
            IpcError::NothingToRedo,
            IpcError::Patch {
                message: "synthetic patch failure".to_owned(),
            },
            IpcError::Deleted {
                path: "synthetic.md".to_owned(),
            },
        ]
    }

    #[test]
    fn serialised_flat_with_kind_and_message() -> Result<(), serde_json::Error> {
        let error = IpcError::NotFound {
            id: "f04-choir-hall".to_owned(),
        };
        assert_eq!(
            serde_json::to_value(&error)?,
            serde_json::json!({
                "kind": "not_found",
                "message": "no record has the id `f04-choir-hall`",
                "findings": null
            })
        );
        assert_eq!(
            serde_json::to_value(IpcError::NoProject)?,
            serde_json::json!({
                "kind": "no_project",
                "message": "no project is open",
                "findings": null
            })
        );
        Ok(())
    }

    #[test]
    fn every_variant_has_a_kind_and_a_non_empty_message() -> Result<(), serde_json::Error> {
        let kinds = [
            "no_project",
            "not_a_project",
            "not_found",
            "index",
            "io",
            "needs_engine",
            "new_project",
            "setting",
            "secret",
            "stale",
            "rejected",
            "changed",
            "nothing_to_undo",
            "nothing_to_redo",
            "patch",
            "deleted",
        ];
        for (error, kind) in every_variant().into_iter().zip(kinds) {
            let value = serde_json::to_value(&error)?;
            let object = value.as_object().map(serde_json::Map::len);
            assert_eq!(object, Some(3), "{value}");
            assert!(
                value["findings"].is_array() == (kind == "rejected"),
                "{value}"
            );
            assert_eq!(value["kind"], kind, "{value}");
            let message = value["message"].as_str().unwrap_or_default();
            assert!(!message.is_empty(), "{value}");
        }
        Ok(())
    }

    #[test]
    fn the_bindings_type_is_the_flat_shape() {
        use specta::Type;
        let mut types = specta::Types::default();
        let error = IpcError::definition(&mut types);
        assert_eq!(error, wire::IpcError::definition(&mut types));
        let names: Vec<_> = types
            .into_sorted_iter()
            .map(|named| named.name.to_string())
            .collect();
        let count = |name: &str| names.iter().filter(|n| *n == name).count();
        assert_eq!(
            (count("IpcError"), count("IpcErrorKind")),
            (1, 1),
            "{names:?}"
        );
    }

    #[test]
    fn a_message_without_the_folder_gets_it() {
        let path = PathBuf::from("synthetic");
        let error = IpcError::opening(&path, StudioError::Project(ProjectError::NoSchemaVersion));
        assert_eq!(error.kind(), wire::IpcErrorKind::NotAProject);
        assert!(
            error.to_string().starts_with("synthetic: theos.toml:"),
            "{error}"
        );
    }

    #[test]
    fn a_missing_theos_toml_is_not_a_project() {
        let path = PathBuf::from("synthetic");
        let error = IpcError::opening(
            &path,
            StudioError::Project(ProjectError::NotAProject { root: path.clone() }),
        );
        assert!(
            matches!(&error, IpcError::NotAProject { message, .. } if message.contains("has no theos.toml")),
            "{error:?}"
        );
    }

    #[test]
    fn io_errors_keep_their_path() {
        let error = IpcError::from(StudioError::Io {
            path: PathBuf::from("synthetic.md"),
            source: std::io::Error::other("synthetic failure"),
        });
        assert_eq!(error.to_string(), "synthetic.md: synthetic failure");
        let error = IpcError::opening(
            Path::new("synthetic"),
            StudioError::Project(ProjectError::Io {
                path: PathBuf::from("synthetic/theos.toml"),
                source: std::io::Error::other("synthetic failure"),
            }),
        );
        assert!(matches!(error, IpcError::Io { .. }), "{error:?}");
    }

    #[test]
    fn a_folder_outside_any_project_is_not_a_project() {
        let error = IpcError::from(StudioError::NotAProject {
            start: PathBuf::from("synthetic"),
        });
        assert!(matches!(error, IpcError::NotAProject { .. }), "{error:?}");
    }

    #[test]
    fn a_record_that_cannot_be_read_is_an_io_error_naming_its_file_once() {
        let file = PathBuf::from("synthetic.md");
        let error = IpcError::from(StudioError::Read {
            path: file.clone(),
            source: ReadError::Io {
                path: file.clone(),
                source: std::io::Error::other("synthetic failure"),
            },
        });
        assert_eq!(
            error,
            IpcError::Io {
                path: "synthetic.md".to_owned(),
                message: "synthetic failure".to_owned(),
            }
        );
        let error = IpcError::from(StudioError::Read {
            path: file,
            source: ReadError::Utf8 {
                position: theos_content::Position { line: 1, column: 2 },
            },
        });
        assert!(
            matches!(&error, IpcError::Io { message, .. } if message.contains("invalid UTF-8")),
            "{error:?}"
        );
    }

    #[test]
    fn opening_fails_as_the_studio_error_says_when_it_is_not_the_project() {
        let error = IpcError::opening(
            Path::new("synthetic"),
            StudioError::NotAProject {
                start: PathBuf::from("synthetic"),
            },
        );
        assert_eq!(error.kind(), wire::IpcErrorKind::NotAProject);
    }

    #[test]
    fn index_errors_are_index_errors() {
        let error = IpcError::from(IndexError::Busy {
            path: PathBuf::from("synthetic.sqlite"),
        });
        assert!(
            matches!(&error, IpcError::Index { message } if message.contains("synthetic.sqlite")),
            "{error:?}"
        );
    }

    #[test]
    fn other_studio_errors_are_index_errors() {
        let error = IpcError::from(StudioError::UserSettings {
            path: PathBuf::from("settings.toml"),
            message: "synthetic".to_owned(),
        });
        assert!(matches!(error, IpcError::Index { .. }), "{error:?}");
    }

    #[test]
    fn command_errors_keep_their_kinds() {
        let kind = |error: CommandError| IpcError::from(error).kind();
        let path = || "synthetic.md".to_owned();
        assert_eq!(
            kind(CommandError::Stale { path: path() }),
            wire::IpcErrorKind::Stale
        );
        assert_eq!(
            kind(CommandError::Changed { path: path() }),
            wire::IpcErrorKind::Changed
        );
        assert_eq!(
            kind(CommandError::NotFound { what: path() }),
            wire::IpcErrorKind::Deleted
        );
        assert_eq!(
            kind(CommandError::NothingToUndo),
            wire::IpcErrorKind::NothingToUndo
        );
        assert_eq!(
            kind(CommandError::NothingToRedo),
            wire::IpcErrorKind::NothingToRedo
        );
        assert_eq!(
            kind(CommandError::Rejected {
                blocking: Vec::new(),
                findings: Vec::new()
            }),
            wire::IpcErrorKind::Rejected
        );
        assert_eq!(
            kind(CommandError::Exists { path: path() }),
            wire::IpcErrorKind::Index
        );
    }

    // AC: CE-34.1
    #[test]
    fn a_refused_patch_is_a_patch_error_naming_the_record() {
        let error = IpcError::from(StudioError::Patch {
            path: "synthetic.md".to_owned(),
            source: theos_content::PatchError::Key {
                key: "Bad Key".to_owned(),
            },
        });
        assert!(
            matches!(&error, IpcError::Patch { message }
                if message.contains("synthetic.md") && message.contains("Bad Key")),
            "{error:?}"
        );
    }

    #[test]
    fn command_errors_wrapping_other_errors_map_like_the_wrapped_error() {
        let read = IpcError::from(CommandError::Read {
            path: "synthetic.md".to_owned(),
            source: ReadError::Io {
                path: PathBuf::from("synthetic.md"),
                source: std::io::Error::other("synthetic failure"),
            },
        });
        assert_eq!(
            read,
            IpcError::Io {
                path: "synthetic.md".to_owned(),
                message: "synthetic failure".to_owned(),
            }
        );
        let index = IpcError::from(CommandError::Index(IndexError::Busy {
            path: PathBuf::from("synthetic.sqlite"),
        }));
        assert!(
            matches!(&index, IpcError::Index { message } if message.contains("synthetic.sqlite")),
            "{index:?}"
        );
        let studio = IpcError::from(CommandError::Studio(StudioError::NotAProject {
            start: PathBuf::from("synthetic"),
        }));
        assert_eq!(studio.kind(), wire::IpcErrorKind::NotAProject);
    }

    // AC: CE-39.2
    #[test]
    fn settings_errors_keep_their_kind_and_key() {
        use theos_studio::settings::Layer;
        let stale = SettingsError::Command(CommandError::Stale {
            path: "settings.toml".to_owned(),
        });
        assert_eq!(
            IpcError::from(stale),
            IpcError::Stale {
                path: "settings.toml".to_owned()
            }
        );
        let store = SettingsError::Store {
            message: "locked".to_owned(),
        };
        assert!(matches!(IpcError::from(store), IpcError::Secret { .. }));
        let keyed = [
            SettingsError::NotAllowed {
                key: "k".to_owned(),
                layer: Layer::User,
            },
            SettingsError::Type {
                key: "k".to_owned(),
                expected: "a switch".to_owned(),
            },
            SettingsError::Unknown {
                key: "k".to_owned(),
            },
            SettingsError::Rule {
                key: "k".to_owned(),
                reason: "no".to_owned(),
            },
        ];
        for error in keyed {
            assert!(matches!(IpcError::from(error), IpcError::Setting { key, .. } if key == "k"),);
        }
        let unkeyed = [
            SettingsError::Toml {
                path: PathBuf::new(),
                message: "bad".to_owned(),
            },
            SettingsError::Io {
                path: PathBuf::from("settings.toml"),
                source: std::io::Error::other("synthetic"),
            },
            SettingsError::Command(CommandError::NotFound {
                what: "x".to_owned(),
            }),
        ];
        for error in unkeyed {
            assert!(
                matches!(IpcError::from(error), IpcError::Setting { key, .. } if key.is_empty()),
            );
        }
    }
}
