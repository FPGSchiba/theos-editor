//! A [`Touch`] from optional texts.

use crate::propose::Touch;

/// The touch of `path` from the text `before` to the text `after`.
pub(crate) fn touch(path: &str, before: Option<&str>, after: Option<&str>) -> Touch {
    Touch {
        path: path.to_owned(),
        before: before.map(str::to_owned),
        after: after.map(str::to_owned),
    }
}
