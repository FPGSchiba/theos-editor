//! Per-OS webview settings for the prose editor: spell check on, and on macOS no automatic
//! spelling correction and no substitution of quotes, dashes or text, so what an author types is
//! what is saved (G5).
//!
//! - Windows (`WebView2`): spell check is on by default; nothing to do.
//! - macOS (`WKWebView`): the settings are process defaults, set by [`prepare`] before any webview
//!   exists (`macos`).
//! - Linux (`WebKitGTK`): the spell checker belongs to the webview's context, set by [`configure`]
//!   (`linux`).

use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Runtime, Webview, WebviewWindow};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

/// Sets the process-wide defaults. Call it before any webview is created. Does nothing on
/// Windows and Linux.
pub fn prepare() {
    #[cfg(target_os = "macos")]
    macos::prepare();
}

/// Sets what belongs to one window's webview. Does nothing on Windows and macOS.
pub fn configure<R: Runtime>(window: &WebviewWindow<R>) {
    configure_webview(window.as_ref());
}

/// [`configure`] for a webview, the form the plugin has at hand.
fn configure_webview<R: Runtime>(webview: &Webview<R>) {
    #[cfg(target_os = "linux")]
    linux::configure(webview);
    #[cfg(not(target_os = "linux"))]
    let _ = webview;
}

/// The plugin: [`configure`] for every webview when it is ready.
#[must_use]
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("theos-webview")
        .on_webview_ready(|webview| configure_webview(&webview))
        .build()
}

#[cfg(test)]
mod tests {
    use tauri::test::{mock_builder, mock_context, noop_assets};
    use tauri::{WebviewUrl, WebviewWindowBuilder};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    // AC: CE-35.3
    #[test]
    fn setup_runs_on_a_window_of_the_mock_runtime() -> TestResult {
        let app = mock_builder()
            .plugin(super::plugin())
            .build(mock_context(noop_assets()))?;
        let window = WebviewWindowBuilder::new(&app, "main", WebviewUrl::default()).build()?;
        super::prepare();
        super::configure(&window);
        Ok(())
    }
}
