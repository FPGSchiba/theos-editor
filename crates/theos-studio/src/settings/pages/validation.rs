//! Content · Validation rules.

use crate::settings::{Page, Source};

/// The Validation rules page; its entries are generated from the rules.
pub static PAGE: Page = Page {
    id: "validation",
    group: "Content",
    title: "Validation rules",
    part: None,
    source: Source::Rules,
};
