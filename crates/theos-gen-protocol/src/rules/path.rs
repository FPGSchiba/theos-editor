//! Normalising the output paths of a manifest.

use std::path::{Component, Path};

/// The path as `/`-joined normal components, or `None` when it is empty, absolute, has a drive
/// prefix or leaves its folder through `..`. Both `/` and `\` separate components, on every OS.
pub fn relative_inside(path: &str) -> Option<String> {
    let unified = path.replace('\\', "/");
    let bytes = unified.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return None;
    }
    let mut parts = Vec::new();
    for component in Path::new(&unified).components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join("/"))
}
