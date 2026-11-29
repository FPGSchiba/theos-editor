//! Drafts: the editor's calls on text that is not saved yet. [`open()`] reads a record file as
//! LF text, [`patch()`] changes front-matter fields of a text, and [`suggest()`] lists the records
//! a `[[` may name at a place. Every offset on the wire counts UTF-16 code units of the LF text
//! ([`offsets`]); the meaning of the text stays in `theos-content`.

mod kind;
pub mod offsets;
pub mod open;
pub mod patch;
pub mod suggest;

pub use offsets::Range16;
pub use open::{Opened, open};
pub use patch::patch;
pub use suggest::{Suggestions, suggest};
