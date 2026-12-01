//! About.

use crate::settings::{Page, Source};

/// The About page: version and the layer paths of this machine.
pub static PAGE: Page = Page {
    id: "about",
    group: "About",
    title: "About",
    part: None,
    source: Source::About,
};
