//! Drafts: the editor's calls on text that is not saved yet. [`open()`] reads a record file as
//! LF text, [`patch()`] changes front-matter fields of a text, [`suggest()`] lists the records
//! a `[[` may name at a place, and [`check()`] returns what the editor draws over a text: links,
//! findings, fields with their editors, the block tree and the callout and beat regions. Every
//! offset on the wire counts UTF-16 code units of the LF text ([`offsets`]); the meaning of the
//! text stays in `theos-content`.

pub mod check;
pub mod fields;
pub mod history;
mod kind;
pub mod merge;
pub mod offsets;
pub mod open;
pub mod patch;
pub mod regions;
pub mod suggest;

pub use check::{Draft, DraftFinding, DraftLink, check};
pub use fields::{DraftField, FieldEditor, FieldSlot};
pub use history::{Saved, Undone, redo, save, undo};
pub use merge::{Merged, merge};
pub use offsets::Range16;
pub use open::{Opened, open};
pub use patch::patch;
pub use regions::{BeatLine, BeatRegion, CalloutRegion, VoiceHead};
pub use suggest::{Suggestions, suggest};
