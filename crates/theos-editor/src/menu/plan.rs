//! The tree the native menu is built from: a plain value, so every OS tests it. [`plan`] puts
//! the model into the macOS shape: the app menu carries About and Quit, Edit is Tauri's built-in
//! one, and the rest follows the model.

use super::model::{MenuItemView, MenuModel, MenuView};

/// The command the app menu's About runs.
const ABOUT: &str = "help.about";
/// The command the app menu's Quit runs.
const QUIT: &str = "app.quit";
/// The command the app menu's Settings… runs (macOS apps keep it there, not in File).
const SETTINGS: &str = "settings.open";
/// The id of the Edit menu, which Tauri's built-in items replace.
const EDIT: &str = "edit";
/// The title of the app menu; macOS shows the app's name for it whatever it says.
const APP_TITLE: &str = "Theos";

/// A predefined menu item of Tauri's (`tauri::menu::PredefinedMenuItem`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Predefined {
    /// About the app.
    About,
    /// The Services submenu.
    Services,
    /// Hide the app.
    Hide,
    /// Hide the other apps.
    HideOthers,
    /// Show every app.
    ShowAll,
    /// Quit the app.
    Quit,
    /// Undo.
    Undo,
    /// Redo.
    Redo,
    /// Cut.
    Cut,
    /// Copy.
    Copy,
    /// Paste.
    Paste,
    /// Select all.
    SelectAll,
}

/// An item of a planned menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlanItem {
    /// A command; its menu item id is the command's id.
    Command {
        /// The command's id.
        id: String,
        /// The label.
        label: String,
        /// The Tauri accelerator, or none.
        accelerator: Option<String>,
        /// Whether the item can be chosen.
        enabled: bool,
    },
    /// An item of Tauri's own.
    Predefined(Predefined),
    /// A line between items.
    Separator,
    /// A submenu, disabled while it has no items.
    Submenu {
        /// The title.
        label: String,
        /// Whether the submenu can be opened.
        enabled: bool,
        /// The items, top down.
        items: Vec<PlanItem>,
    },
}

/// A planned menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanMenu {
    /// The id: the model's, or `app` for the app menu.
    pub id: String,
    /// The title.
    pub label: String,
    /// The items, top down.
    pub items: Vec<PlanItem>,
}

/// The menus Rust builds, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuPlan {
    /// The menus.
    pub menus: Vec<PlanMenu>,
}

/// The menus Rust builds for `model`: the app menu first (About and Quit from the model when it
/// has them, else Tauri's own), Tauri's Edit where the model has its Edit (else after the first
/// menu of the model), and the other menus from the model without About, Quit and `edit.*`; a
/// menu left without items is not built.
#[must_use]
pub fn plan(model: &MenuModel) -> MenuPlan {
    let mut menus = vec![app_menu(model)];
    let mut edit_placed = false;
    for view in &model.menus {
        if view.id == EDIT {
            menus.push(edit_menu());
            edit_placed = true;
        } else if let Some(menu) = model_menu(view) {
            menus.push(menu);
        }
    }
    if !edit_placed {
        let at = menus.len().min(2);
        menus.insert(at, edit_menu());
    }
    MenuPlan { menus }
}

/// The app menu: About, Settings… (when the model has it), Services, Hide, Hide Others, Show All
/// and Quit.
fn app_menu(model: &MenuModel) -> PlanMenu {
    let about =
        find_command(&model.menus, ABOUT).unwrap_or(PlanItem::Predefined(Predefined::About));
    let quit = find_command(&model.menus, QUIT).unwrap_or(PlanItem::Predefined(Predefined::Quit));
    let mut items = vec![about, PlanItem::Separator];
    if let Some(settings) = find_command(&model.menus, SETTINGS) {
        items.extend([settings, PlanItem::Separator]);
    }
    items.extend([
        PlanItem::Predefined(Predefined::Services),
        PlanItem::Predefined(Predefined::Hide),
        PlanItem::Predefined(Predefined::HideOthers),
        PlanItem::Predefined(Predefined::ShowAll),
        PlanItem::Separator,
        quit,
    ]);
    PlanMenu {
        id: "app".to_owned(),
        label: APP_TITLE.to_owned(),
        items,
    }
}

/// Edit with Tauri's built-in items: `WKWebView` needs them for text editing in fields.
fn edit_menu() -> PlanMenu {
    use Predefined::{Copy, Cut, Paste, Redo, SelectAll, Undo};
    let item = PlanItem::Predefined;
    PlanMenu {
        id: EDIT.to_owned(),
        label: "Edit".to_owned(),
        items: vec![
            item(Undo),
            item(Redo),
            PlanItem::Separator,
            item(Cut),
            item(Copy),
            item(Paste),
            item(SelectAll),
        ],
    }
}

/// The menu `view` as planned, or `None` when nothing is left in it.
fn model_menu(view: &MenuView) -> Option<PlanMenu> {
    let items = convert(&view.items);
    (!items.is_empty()).then(|| PlanMenu {
        id: view.id.clone(),
        label: view.label.clone(),
        items,
    })
}

/// Whether the native menu carries the command `id` elsewhere or builds none of it.
fn left_out(id: &str) -> bool {
    id == ABOUT || id == QUIT || id == SETTINGS || id.starts_with("edit.")
}

/// `items` as planned, without the commands [`left_out`] and without a separator that would
/// start, end or double a run.
fn convert(items: &[MenuItemView]) -> Vec<PlanItem> {
    let mut out: Vec<PlanItem> = Vec::new();
    for item in items {
        let planned = match item {
            MenuItemView::Command { id, .. } if left_out(id) => continue,
            MenuItemView::Command {
                id,
                label,
                accelerator,
                enabled,
            } => command(id, label, accelerator.as_deref(), *enabled),
            MenuItemView::Separator => {
                if matches!(out.last(), None | Some(PlanItem::Separator)) {
                    continue;
                }
                PlanItem::Separator
            }
            MenuItemView::Submenu { label, items } => {
                let items = convert(items);
                PlanItem::Submenu {
                    label: label.clone(),
                    enabled: !items.is_empty(),
                    items,
                }
            }
        };
        out.push(planned);
    }
    if out.last() == Some(&PlanItem::Separator) {
        out.pop();
    }
    out
}

/// The command row of the model as planned: its fields as the model has them (the UI decides which
/// commands have no accelerator, such as Close tab).
fn command(id: &str, label: &str, accelerator: Option<&str>, enabled: bool) -> PlanItem {
    PlanItem::Command {
        id: id.to_owned(),
        label: label.to_owned(),
        accelerator: accelerator.map(str::to_owned),
        enabled,
    }
}

/// The command `id` wherever the model has it, as planned.
fn find_command(menus: &[MenuView], id: &str) -> Option<PlanItem> {
    fn search(items: &[MenuItemView], id: &str) -> Option<PlanItem> {
        items.iter().find_map(|item| match item {
            MenuItemView::Command {
                id: found,
                label,
                accelerator,
                enabled,
            } if found == id => Some(command(found, label, accelerator.as_deref(), *enabled)),
            MenuItemView::Submenu { items, .. } => search(items, id),
            _ => None,
        })
    }
    menus.iter().find_map(|menu| search(&menu.items, id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str) -> MenuItemView {
        MenuItemView::Command {
            id: id.to_owned(),
            label: id.to_owned(),
            accelerator: None,
            enabled: true,
        }
    }

    // AC: CE-39.1
    #[test]
    fn a_separator_never_starts_doubles_or_ends_a_run() {
        let items = [
            MenuItemView::Separator,
            item("file.open"),
            MenuItemView::Separator,
            MenuItemView::Separator,
            item("file.close"),
            MenuItemView::Separator,
        ];
        let planned = convert(&items);
        assert_eq!(planned.len(), 3, "{planned:?}");
        assert_eq!(planned[1], PlanItem::Separator);
    }
}
