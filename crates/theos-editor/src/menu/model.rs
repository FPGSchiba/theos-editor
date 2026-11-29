//! The menu model the UI sends through `menu_set`: the resolved menus (labels, keys as Tauri
//! accelerators, enabled states), one value for the command table and the keymap. Its types are
//! exported for the UI through tauri-specta.

use serde::{Deserialize, Serialize};

/// The menus of the native menu bar, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct MenuModel {
    /// The menus.
    pub menus: Vec<MenuView>,
}

/// One menu: its id (`file`), its title and its items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct MenuView {
    /// The menu's id.
    pub id: String,
    /// The title.
    pub label: String,
    /// The items, top down.
    pub items: Vec<MenuItemView>,
}

/// An item of a menu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MenuItemView {
    /// A command; the item's id is the command's id.
    Command {
        /// The command's id (`file.save`).
        id: String,
        /// The label.
        label: String,
        /// The key as a Tauri accelerator (`CmdOrCtrl+S`), or none.
        accelerator: Option<String>,
        /// Whether the item can be chosen.
        enabled: bool,
    },
    /// A line between items.
    Separator,
    /// A submenu; it is disabled while it has no items.
    Submenu {
        /// The title.
        label: String,
        /// The items, top down.
        items: Vec<MenuItemView>,
    },
}
