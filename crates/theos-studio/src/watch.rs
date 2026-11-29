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
        let base = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let handler_base = base.clone();
        let mut debouncer =
            new_debouncer(
                debounce,
                None,
                move |result: DebounceEventResult| match result {
                    Ok(events) => {
                        let matters = events
                            .iter()
                            .flat_map(|event| event.paths.iter())
                            .filter_map(|path| relative(&handler_base, path))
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
            .watch(&base, RecursiveMode::Recursive)
            .map_err(|error| watch_error(error.to_string()))?;
        Ok(Watcher {
            _debouncer: debouncer,
        })
    }
}

/// `path` relative to `base`, with `/`, or `None` outside it. Tolerates a `\?\` prefix and, on
/// Windows, a different case.
fn relative(base: &Path, path: &Path) -> Option<String> {
    let stripped = path
        .strip_prefix(base)
        .map(Path::to_path_buf)
        .ok()
        .or_else(|| {
            let (base, path) = (plain(base), plain(path));
            path.strip_prefix(&base)
                .ok()
                .map(Path::to_path_buf)
                .or_else(|| {
                    if cfg!(windows) {
                        let (b, p) = (
                            base.to_string_lossy().to_lowercase(),
                            path.to_string_lossy(),
                        );
                        let p_lower = p.to_lowercase();
                        p_lower
                            .strip_prefix(&b)
                            .map(|rest| PathBuf::from(p[p.len() - rest.len()..].to_string()))
                    } else {
                        None
                    }
                })
        })?;
    let parts: Vec<_> = stripped
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    Some(parts.join("/"))
}

fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    PathBuf::from(text.strip_prefix(r"\?\").unwrap_or(&text).to_string())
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
        let base = Path::new("/p");
        assert_eq!(
            relative(base, Path::new("/p/world/a.md")).as_deref(),
            Some("world/a.md")
        );
        assert_eq!(relative(base, Path::new("/q/a.md")), None);
    }
}
