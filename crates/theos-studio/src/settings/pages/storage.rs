//! Versioning · Storage.

use crate::settings::{DefaultValue, Layers, Page, Setting, Source, ValueType};

/// The settings of the page.
static SETTINGS: &[Setting] = &[Setting {
    key: "binaries_root",
    label: "Binaries folder",
    help: "Where large binary files live, outside git.",
    value: ValueType::Folder,
    default: DefaultValue::None,
    layers: Layers::UserOnly,
}];

/// The Storage page.
pub static PAGE: Page = Page {
    id: "storage",
    group: "Versioning",
    title: "Storage",
    part: None,
    source: Source::Static(SETTINGS),
};
