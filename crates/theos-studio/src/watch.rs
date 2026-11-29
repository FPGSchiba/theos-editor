//! A debounced watcher on the project folder, for changes made by other processes.

use std::path::{Path, PathBuf};
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};
use theos_content::is_record_path;

use crate::StudioError;

/// Watches a project folder; drop it to stop. `on_change` runs on the watcher's thread, at most
/// once per debounce window, when a kept path changed.
pub struct Watcher {
    _debouncer: Debouncer<RecommendedWatcher, RecommendedCache>,
}

impl Watcher {
    /// Starts watching `root`, calling `on_change` after each debounced batch that touched a
    /// path that matters ([`kept`]).
    ///
    /// # Errors
    ///
    /// [`StudioError::Watch`] when the platform watcher cannot start or cannot watch `root`.
    pub fn start(
        root: &Path,
        debounce: Duration,
        on_change: impl Fn() + Send + 'static,
    ) -> Result<Watcher, StudioError> {
        let watch_error = |message: String| StudioError::Watch {
            root: root.to_path_buf(),
            message,
        };
        let canonical = dunce::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let bases = vec![root.to_path_buf(), canonical.clone()];
        let mut debouncer =
            new_debouncer(
                debounce,
                None,
                move |result: DebounceEventResult| match result {
                    Ok(events) => {
                        let matters = events
                            .iter()
                            .flat_map(|event| event.paths.iter())
                            .filter_map(|path| relative(&bases, path))
                            .any(|path| kept(&path));
                        tracing::debug!(events = events.len(), matters, "watch batch");
                        if matters {
                            on_change();
                        }
                    }
                    Err(errors) => {
                        for error in errors {
                            tracing::warn!(%error, "watch error");
                        }
                    }
                },
            )
            .map_err(|error| watch_error(error.to_string()))?;
        debouncer
            .watch(&canonical, RecursiveMode::Recursive)
            .map_err(|error| watch_error(error.to_string()))?;
        Ok(Watcher {
            _debouncer: debouncer,
        })
    }
}

/// `path` relative to the first of `bases` that contains it, with `/`, or `None` when none does.
/// Bases and path are compared without a verbatim prefix, whole components only.
fn relative(bases: &[PathBuf], path: &Path) -> Option<String> {
    let path = dunce::simplified(path);
    bases.iter().find_map(|base| {
        let rest = path.strip_prefix(dunce::simplified(base)).ok()?;
        let parts: Vec<_> = rest
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        Some(parts.join("/"))
    })
}

/// Whether a changed path (relative to the root, `/`) matters: records ([`is_record_path`]) and
/// `theos.toml`, `.theos/settings.toml`; never `.git/**` or `.theos/cache/**`.
pub(crate) fn kept(relative: &str) -> bool {
    if relative == "theos.toml" || relative == ".theos/settings.toml" {
        return true;
    }
    is_record_path(relative)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bases(base: &str) -> Vec<PathBuf> {
        vec![PathBuf::from(base)]
    }

    #[test]
    fn kept_paths() {
        assert!(kept("world/f04.md"));
        assert!(!kept(".theos/cache/index.sqlite"));
        assert!(!kept(".git/index"));
        assert!(kept("theos.toml"));
        assert!(kept(".theos/settings.toml"));
    }

    #[test]
    fn relative_strips_the_root() {
        let root = bases("/p");
        assert_eq!(
            relative(&root, Path::new("/p/world/a.md")).as_deref(),
            Some("world/a.md")
        );
        assert_eq!(relative(&root, Path::new("/q/a.md")), None);
    }

    #[test]
    fn relative_matches_whole_components() {
        assert_eq!(relative(&bases("/proj"), Path::new("/project2/x")), None);
    }

    #[cfg(windows)]
    #[test]
    fn relative_ignores_the_verbatim_prefix() {
        let plain = bases(r"C:\proj");
        let verbatim = bases(r"\\?\C:\proj");
        assert_eq!(
            relative(&verbatim, Path::new(r"C:\proj\world\a.md")).as_deref(),
            Some("world/a.md")
        );
        assert_eq!(
            relative(&plain, Path::new(r"\\?\C:\proj\world\a.md")).as_deref(),
            Some("world/a.md")
        );
        assert_eq!(relative(&plain, Path::new(r"C:\project2\x")), None);
    }
}
