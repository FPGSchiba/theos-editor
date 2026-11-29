//! Editor · Appearance.

use crate::settings::{Choice, DefaultValue, Layers, Page, Setting, Source, ValueType};

/// The themes of `appearance.theme`.
const THEMES: &[Choice] = &[
    Choice {
        value: "grid-noir",
        label: "Grid Noir",
    },
    Choice {
        value: "grid-light",
        label: "Grid Light",
    },
    Choice {
        value: "system",
        label: "System",
    },
];

/// The settings of the page.
static SETTINGS: &[Setting] = &[Setting {
    key: "appearance.theme",
    label: "Theme",
    help: "System follows the operating system and changes with it.",
    value: ValueType::Choice(THEMES),
    default: DefaultValue::Text("system"),
    layers: Layers::UserOnly,
}];

/// The Appearance page.
pub static PAGE: Page = Page {
    id: "appearance",
    group: "Editor",
    title: "Appearance",
    part: None,
    source: Source::Static(SETTINGS),
};
