//! Setting definitions and the pages that group them (P14 §5.3).

mod def;
pub mod pages;

pub use def::{Choice, DefaultValue, Layer, Layers, Page, Setting, Source, ValueType};
pub use pages::{PAGES, setting};
