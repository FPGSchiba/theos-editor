//! Setting definitions and the pages that group them (P14 §5.3).

mod def;
pub mod generators;
pub mod layers;
mod mask;
pub mod os_store;
pub mod pages;
pub mod resolve;
mod rules_page;
pub mod view;
pub mod write;

use std::io;
use std::path::PathBuf;

use thiserror::Error;

use crate::command::CommandError;

/// The file name of the user settings, inside the config folder.
pub const USER_FILE: &str = "settings.toml";
/// The project settings file, relative to the project root.
pub const PROJECT_FILE: &str = theos_content::settings::SETTINGS;

pub use def::{Choice, DefaultValue, Layer, Layers, Page, Setting, Source, ValueType};
pub use pages::{PAGES, setting};

/// What can go wrong when reading, checking or writing settings.
#[derive(Debug, Error)]
pub enum SettingsError {
    /// A settings file is not valid TOML.
    #[error("settings file {} does not parse: {message}", path.display())]
    Toml {
        /// The file; empty when the text did not come from a file.
        path: PathBuf,
        /// The parser's message.
        message: String,
    },
    /// A settings file could not be read or written.
    #[error("settings file {}: {source}", path.display())]
    Io {
        /// The file.
        path: PathBuf,
        /// The cause.
        source: io::Error,
    },
    /// The key may not be set in that layer.
    #[error("`{key}` cannot be set in the {layer:?} layer")]
    NotAllowed {
        /// The dotted key.
        key: String,
        /// The refused layer.
        layer: Layer,
    },
    /// The value has the wrong type.
    #[error("`{key}` expects {expected}")]
    Type {
        /// The dotted key.
        key: String,
        /// The expected type.
        expected: String,
    },
    /// The key has no definition.
    #[error("unknown setting `{key}`")]
    Unknown {
        /// The dotted key.
        key: String,
    },
    /// The value breaks a rule of the setting.
    #[error("`{key}`: {reason}")]
    Rule {
        /// The dotted key.
        key: String,
        /// Why it is refused.
        reason: String,
    },
    /// The credential store failed.
    #[error("credential store: {message}")]
    Store {
        /// The store's message.
        message: String,
    },
    /// A project write through the command layer failed.
    #[error(transparent)]
    Command(#[from] CommandError),
}
