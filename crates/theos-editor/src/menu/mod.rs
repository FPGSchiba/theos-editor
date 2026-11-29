//! The native menu on macOS. The UI sends the model it resolves from the one command table and
//! keymap (`menu_set`, [`MenuModel`]); [`plan`] puts it into the macOS shape and the macOS side
//! builds Tauri's menu from that. A click on one of our items emits `menu://command` with the
//! command's id, and the UI runs it. Windows and Linux get no native menu: the UI draws its own
//! bar there.
//!
//! The app menu carries About and Quit, Edit is Tauri's built-in one (`WKWebView` needs it for text
//! fields), and there is no item on Cmd+W (Close tab has no accelerator), so Cmd+W closes a tab
//! where Tauri's default menu would close the window (CE-32.2). [`plan`] is plain data, so every
//! OS tests it; only [`install`] and [`set`] differ per OS. `main` installs the menu on the real
//! runtime; a manual start on macOS checks the built menu.

#[cfg(target_os = "macos")]
mod mac;
mod model;
mod plan;

pub use model::{MenuItemView, MenuModel, MenuView};
pub use plan::{MenuPlan, PlanItem, PlanMenu, Predefined, plan};

/// Sets the menu of macOS in place of Tauri's default one: the app menu and Edit, until the UI
/// sends its model.
#[cfg(target_os = "macos")]
#[must_use]
pub fn install<R: tauri::Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder
        .menu(mac::initial)
        .on_menu_event(|app, event| mac::on_event(app, &event))
}

/// Windows and Linux: no menu, as Tauri gives them none.
#[cfg(not(target_os = "macos"))]
#[must_use]
pub fn install<R: tauri::Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder
}

/// Builds the native menu for `model` and sets it as the app's menu. The work runs on the main
/// thread, which macOS menus need; a failure is logged.
#[cfg(target_os = "macos")]
pub fn set<R: tauri::Runtime>(app: &tauri::AppHandle<R>, model: MenuModel) {
    let handle = app.clone();
    let sent = app.run_on_main_thread(move || {
        if let Err(error) = mac::set(&handle, &model) {
            tracing::error!(%error, "the native menu could not be built");
        }
    });
    if let Err(error) = sent {
        tracing::error!(%error, "the native menu could not be sent to the main thread");
    }
}

/// Windows and Linux: builds nothing.
#[cfg(not(target_os = "macos"))]
pub fn set<R: tauri::Runtime>(_app: &tauri::AppHandle<R>, _model: MenuModel) {}

/// Sets the native menu from a model, without naming the runtime: the managed state the IPC
/// command `menu_set` reaches the app through (tauri-specta commands cannot be generic).
pub struct Sink(Box<dyn Fn(MenuModel) + Send + Sync>);

impl Sink {
    /// A sink that sets the menu of `app`.
    #[must_use]
    pub fn new<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> Sink {
        Sink(Box::new(move |model| set(&app, model)))
    }

    /// Sets the native menu from `model`; builds nothing off macOS.
    pub fn set(&self, model: MenuModel) {
        (self.0)(model);
    }
}

/// The plugin that manages the [`Sink`], so `menu_set` reaches the app. A plugin and not
/// `Builder::setup`, which a later call replaces: `main` and the tests keep their own.
#[must_use]
pub fn plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("theos-menu")
        .setup(|app, _api| {
            tauri::Manager::manage(app, Sink::new(app.clone()));
            Ok(())
        })
        .build()
}
