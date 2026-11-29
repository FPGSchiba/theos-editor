//! The theme the page starts with (P14 §5.7): Rust reads the user layer before the window shows
//! and hands it to the page in the initialisation script, so the first paint has the right theme.

use std::path::Path;

use tauri::Runtime;
use tauri::plugin::{Builder, TauriPlugin};
use theos_studio::settings::resolve::{get_text, load};
use theos_studio::settings::{ValueType, setting};
use theos_studio::user_settings;

/// The key of the setting.
const KEY: &str = "appearance.theme";

/// The theme of the user layer, `system` when there is none.
#[must_use]
pub fn current() -> String {
    current_in(user_settings::folder().as_deref())
}

/// [`current`] for the user settings in `folder`.
#[must_use]
pub fn current_in(folder: Option<&Path>) -> String {
    let layered = load(folder, None).ok();
    let theme = layered.and_then(|layered| get_text(&layered, KEY));
    theme.filter(|theme| allowed(theme)).unwrap_or_else(system)
}

fn system() -> String {
    "system".to_owned()
}

/// Whether `theme` is one of the choices of the setting.
fn allowed(theme: &str) -> bool {
    setting(KEY).is_some_and(|def| match def.value {
        ValueType::Choice(choices) => choices.iter().any(|choice| choice.value == theme),
        _ => false,
    })
}

/// The initialisation script that names `theme`; a theme that is no choice becomes `system`.
fn script(theme: &str) -> Result<String, serde_json::Error> {
    let theme = if allowed(theme) {
        theme.to_owned()
    } else {
        system()
    };
    Ok(format!(
        "window.__THEOS_THEME__ = {};",
        serde_json::to_string(&theme)?
    ))
}

/// The plugin that runs the script in every page, before the page's own scripts.
#[must_use]
pub fn plugin<R: Runtime>(theme: &str) -> TauriPlugin<R> {
    let script =
        script(theme).unwrap_or_else(|_| "window.__THEOS_THEME__ = \"system\";".to_owned());
    Builder::new("theos-theme").js_init_script(script).build()
}

#[cfg(test)]
mod tests {
    use super::*;

    // AC: CE-39.5
    #[test]
    fn theme_script_names_the_user_theme() -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        std::fs::write(
            folder.path().join("settings.toml"),
            "[appearance]\ntheme = \"grid-light\"\n",
        )?;
        assert_eq!(current_in(Some(folder.path())), "grid-light");
        assert_eq!(
            script("grid-light")?,
            "window.__THEOS_THEME__ = \"grid-light\";"
        );
        Ok(())
    }

    // AC: CE-39.5
    #[test]
    fn no_file_or_a_wrong_value_is_system() -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        assert_eq!(current_in(Some(folder.path())), "system");
        assert_eq!(current_in(None), "system");
        std::fs::write(
            folder.path().join("settings.toml"),
            "[appearance]\ntheme = \"neon\"\n",
        )?;
        assert_eq!(current_in(Some(folder.path())), "system");
        assert_eq!(
            script("\"; alert(1); //")?,
            "window.__THEOS_THEME__ = \"system\";"
        );
        Ok(())
    }
}
