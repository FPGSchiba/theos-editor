//! Linux: `WebKitGTK`'s spell checker belongs to the webview's web context.

use tauri::{Runtime, Webview};
use webkit2gtk::{WebContextExt, WebViewExt};

/// The spell-check languages. `WebKitGTK` has no default list, so without one nothing is checked.
const LANGUAGES: [&str; 1] = ["en_US"];

/// Turns the spell checker on for the webview's context.
pub(super) fn configure<R: Runtime>(webview: &Webview<R>) {
    let result = webview.with_webview(|platform| {
        if let Some(context) = platform.inner().context() {
            context.set_spell_checking_languages(&LANGUAGES);
            context.set_spell_checking_enabled(true);
        }
    });
    if let Err(error) = result {
        tracing::warn!(%error, "the spell checker could not be set up");
    }
}

#[cfg(test)]
mod tests {
    use tauri::test::{mock_builder, mock_context, noop_assets};
    use tauri::{WebviewUrl, WebviewWindowBuilder};

    // AC: CE-35.3
    #[test]
    fn configure_runs_on_the_mock_runtime_without_a_panic() -> Result<(), Box<dyn std::error::Error>>
    {
        let app = mock_builder().build(mock_context(noop_assets()))?;
        let window = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default()).build()?;
        super::configure(window.as_ref());
        Ok(())
    }
}
