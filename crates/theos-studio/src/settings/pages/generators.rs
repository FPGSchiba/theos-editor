//! Integrations · Generators.

use crate::settings::{Page, Source};

/// The Generators page; its entries are generated from the merged generator tables.
pub static PAGE: Page = Page {
    id: "generators",
    group: "Integrations",
    title: "Generators",
    part: None,
    source: Source::Generators,
};
