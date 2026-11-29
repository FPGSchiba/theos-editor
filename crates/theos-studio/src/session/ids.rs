//! Reserved id blocks (spec P07 §5.4): each session holds 100 numbers per numbered prefix, so that
//! sessions and the human never pick the same number. Prefixes are spelled as registry files
//! spell them: the letters without the dash, `T` for `T-`.

use std::path::Path;

use theos_content::KindRegistry;
use theos_vcs::{Git, branch_files};

use super::error::SessionError;
use super::registry::{Registry, SessionFile};
use crate::lock::LockGuard;
use crate::workspace::Workspace;

/// How many numbers a block holds.
pub const BLOCK: u64 = 100;

/// The refs of the session branches.
const BRANCHES: &str = "refs/heads/agent/";

/// The numbered prefixes of the kinds in `registry`, as `T`, `B`, `C`, `S`, `Q`.
#[must_use]
pub fn numbered_prefixes(registry: &KindRegistry) -> Vec<String> {
    let mut prefixes: Vec<String> = registry
        .kinds()
        .filter_map(|spec| spec.id.number_prefix())
        .map(|prefix| prefix.trim_end_matches('-').to_owned())
        .collect();
    prefixes.sort();
    prefixes.dedup();
    prefixes
}

/// The number in `id` when it is `<prefix>-<digits>`.
fn number_of(id: &str, prefix: &str) -> Option<u64> {
    let digits = id.strip_prefix(prefix)?.strip_prefix('-')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// Reserves a block of [`BLOCK`] numbers of `prefix` and returns its first and last number. The
/// block starts one above the highest of the workspace index's ids, every block of every registry
/// file, the ids on every `agent/*` branch and the high-water mark; the mark is raised to the
/// block's end. The caller holds the repo lock (`held`) and records the block in its session file.
///
/// # Errors
///
/// [`SessionError::Git`] when git fails, [`SessionError::Registry`] or [`SessionError::Io`] when
/// a registry file fails, and [`SessionError::Index`] when the index fails.
pub fn reserve(
    project_root: &Path,
    git: &Git,
    workspace: &Workspace,
    prefix: &str,
    _held: &LockGuard,
) -> Result<[u64; 2], SessionError> {
    let registry = Registry::at(project_root);
    let mut highest = 0_u64;
    for record in workspace.index().records()? {
        highest = highest.max(number_of(&record.id, prefix).unwrap_or(0));
    }
    for (key, block) in reserved(project_root)? {
        if key == prefix {
            highest = highest.max(block[1]);
        }
    }
    for path in branch_files::paths(git, project_root, BRANCHES)? {
        let stem = path
            .rsplit('/')
            .next()
            .and_then(|name| name.strip_suffix(".md"));
        highest = highest.max(stem.and_then(|id| number_of(id, prefix)).unwrap_or(0));
    }
    let block = [highest + 1, highest + BLOCK];
    registry.raise_high_water(prefix, block[1])?;
    Ok(block)
}

/// The next unused number of `prefix` in the blocks of `file`, formatted as an id (`T-010`: the
/// prefix, a dash, at least three digits). The number is never handed out again. `None` when the
/// blocks hold no more.
pub fn next_in_block(file: &mut SessionFile, prefix: &str) -> Option<String> {
    let blocks = file.ids.get(prefix)?;
    let wanted = file.next_numbers.get(prefix).copied().unwrap_or(0);
    let number = blocks
        .iter()
        .filter(|block| block[1] >= wanted)
        .map(|block| block[0].max(wanted))
        .min()?;
    // `next_id`'s width rule: as wide as the widest id, at least three digits. No id of the
    // prefix is above its blocks' ends, so the widest end stands for the widest id.
    let widest = blocks.iter().map(|block| block[1]).max().unwrap_or(0);
    let width = widest.to_string().len().max(3);
    file.next_numbers.insert(prefix.to_owned(), number + 1);
    Some(format!("{prefix}-{number:0width$}"))
}

/// Every range of numbers that sessions hold: the blocks of every registry file, and per prefix
/// everything up to the high-water mark (`[1, mark]`), as `(prefix, [first, last])`.
///
/// # Errors
///
/// A registry file that cannot be read, as [`Registry::all`] and [`Registry::high_water`].
pub fn reserved(project_root: &Path) -> Result<Vec<(String, [u64; 2])>, SessionError> {
    let registry = Registry::at(project_root);
    let mut found = Vec::new();
    for file in registry.all()? {
        // An unreadable file must not block every open; the high-water file still covers its
        // blocks.
        let file = match file {
            Ok(file) => file,
            Err(error) => {
                tracing::warn!(%error, "skipping an unreadable session file while reading blocks");
                continue;
            }
        };
        for (prefix, blocks) in file.ids {
            found.extend(blocks.into_iter().map(|block| (prefix.clone(), block)));
        }
    }
    found.extend(
        registry
            .high_water()?
            .into_iter()
            .map(|(prefix, mark)| (prefix, [1, mark])),
    );
    Ok(found)
}
