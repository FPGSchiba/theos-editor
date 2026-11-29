//! The macOS side: a [`MenuPlan`] as Tauri's menu, and a click as the event `menu://command`.
//! Building needs the macOS main thread, which no test has (Tauri's mock builder turns the
//! default menu off for that reason): a manual start on macOS checks the built menu.

use serde::Serialize;
use tauri::menu::{
    IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu as TauriSubmenu,
};
use tauri::{AppHandle, Emitter, Runtime};

use super::model::MenuModel;
use super::plan::{MenuPlan, PlanItem, Predefined, plan};

/// The event a click on a command's item sends; its payload is [`Clicked`].
pub const EVENT: &str = "menu://command";

/// The payload of [`EVENT`]: the id of the command clicked.
#[derive(Clone, Debug, Serialize)]
pub struct Clicked {
    /// The command's id.
    pub id: String,
}

/// The menu before the UI has sent its model: the app menu and Edit.
pub fn initial<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    build(app, &plan(&MenuModel::default()))
}

/// Sets the menu for `model` as the app's menu.
pub fn set<R: Runtime>(app: &AppHandle<R>, model: &MenuModel) -> tauri::Result<()> {
    app.set_menu(build(app, &plan(model))?)?;
    Ok(())
}

/// Sends [`EVENT`] for a click on one of our items; Tauri's own items do their work themselves.
pub fn on_event<R: Runtime>(app: &AppHandle<R>, event: &MenuEvent) {
    let clicked = Clicked {
        id: event.id().0.clone(),
    };
    if let Err(error) = app.emit(EVENT, clicked) {
        tracing::error!(%error, "the menu click could not be sent");
    }
}

/// `plan` as Tauri's menu.
fn build<R: Runtime>(app: &AppHandle<R>, plan: &MenuPlan) -> tauri::Result<Menu<R>> {
    let menu = Menu::new(app)?;
    for entry in &plan.menus {
        let submenu = TauriSubmenu::new(app, &entry.label, true)?;
        append_all(app, &submenu, &entry.items)?;
        menu.append(&submenu)?;
    }
    Ok(menu)
}

fn append_all<R: Runtime>(
    app: &AppHandle<R>,
    submenu: &TauriSubmenu<R>,
    items: &[PlanItem],
) -> tauri::Result<()> {
    for item in items {
        append(app, submenu, item)?;
    }
    Ok(())
}

fn append<R: Runtime>(
    app: &AppHandle<R>,
    submenu: &TauriSubmenu<R>,
    item: &PlanItem,
) -> tauri::Result<()> {
    match item {
        PlanItem::Command {
            id,
            label,
            accelerator,
            enabled,
        } => submenu.append(&MenuItem::with_id(
            app,
            id,
            label,
            *enabled,
            accelerator.as_deref(),
        )?),
        PlanItem::Predefined(predefined) => submenu.append(&predefined_item(app, *predefined)?),
        PlanItem::Separator => submenu.append(&PredefinedMenuItem::separator(app)?),
        PlanItem::Submenu {
            label,
            enabled,
            items,
        } => {
            let inner = TauriSubmenu::new(app, label, *enabled)?;
            append_all(app, &inner, items)?;
            submenu.append(&inner as &dyn IsMenuItem<R>)
        }
    }
}

fn predefined_item<R: Runtime>(
    app: &AppHandle<R>,
    item: Predefined,
) -> tauri::Result<PredefinedMenuItem<R>> {
    match item {
        Predefined::About => PredefinedMenuItem::about(app, None, None),
        Predefined::Services => PredefinedMenuItem::services(app, None),
        Predefined::Hide => PredefinedMenuItem::hide(app, None),
        Predefined::HideOthers => PredefinedMenuItem::hide_others(app, None),
        Predefined::ShowAll => PredefinedMenuItem::show_all(app, None),
        Predefined::Quit => PredefinedMenuItem::quit(app, None),
        Predefined::Undo => PredefinedMenuItem::undo(app, None),
        Predefined::Redo => PredefinedMenuItem::redo(app, None),
        Predefined::Cut => PredefinedMenuItem::cut(app, None),
        Predefined::Copy => PredefinedMenuItem::copy(app, None),
        Predefined::Paste => PredefinedMenuItem::paste(app, None),
        Predefined::SelectAll => PredefinedMenuItem::select_all(app, None),
    }
}
