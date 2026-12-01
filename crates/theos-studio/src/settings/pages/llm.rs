//! AI Authoring · LLM endpoint.

use crate::settings::{DefaultValue, Layers, Page, Setting, Source, ValueType};

/// The settings of the page.
static SETTINGS: &[Setting] = &[
    Setting {
        key: "llm.endpoint",
        label: "Endpoint URL",
        help: "The URL of the LLM service.",
        value: ValueType::Text,
        default: DefaultValue::None,
        layers: Layers::UserOnly,
    },
    Setting {
        key: "llm.api_key",
        label: "API key",
        help: "API keys live in the OS credential store, never in a file.",
        value: ValueType::Secret,
        default: DefaultValue::None,
        layers: Layers::UserOnly,
    },
];

/// The LLM endpoint page.
pub static PAGE: Page = Page {
    id: "llm",
    group: "AI Authoring",
    title: "LLM endpoint",
    part: None,
    source: Source::Static(SETTINGS),
};
