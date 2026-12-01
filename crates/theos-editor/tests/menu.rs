//! The native macOS menu from the model the UI sends (P51 §5.4). `plan` is the tree Rust builds,
//! a plain value, so every OS tests it; building it needs the macOS main thread, which no test
//! has, so a manual start on macOS checks the built menu.

use serde_json::json;
use theos_editor::menu::{
    self, MenuItemView, MenuModel, MenuPlan, MenuView, PlanItem, PlanMenu, Predefined,
};

/// A command row of the model.
fn command(id: &str, label: &str, accelerator: Option<&str>, enabled: bool) -> MenuItemView {
    MenuItemView::Command {
        id: id.into(),
        label: label.into(),
        accelerator: accelerator.map(str::to_owned),
        enabled,
    }
}

fn menu_of(id: &str, label: &str, items: Vec<MenuItemView>) -> MenuView {
    MenuView {
        id: id.into(),
        label: label.into(),
        items,
    }
}

/// A model as the UI resolves it for macOS: File with Quit last, Edit, View with a Layout
/// submenu and an empty one, Go and Help with About only.
fn model() -> MenuModel {
    MenuModel {
        menus: vec![
            menu_of(
                "file",
                "File",
                vec![
                    command("project.open", "Open Project…", Some("CmdOrCtrl+O"), true),
                    command("file.save", "Save", Some("CmdOrCtrl+S"), false),
                    MenuItemView::Separator,
                    command("tab.close", "Close Tab", None, true),
                    MenuItemView::Separator,
                    command("app.quit", "Quit", Some("CmdOrCtrl+Q"), true),
                ],
            ),
            menu_of(
                "edit",
                "Edit",
                vec![command("edit.undo", "Undo", None, false)],
            ),
            menu_of(
                "view",
                "View",
                vec![
                    command("palette.open", "Command Palette", Some("CmdOrCtrl+K"), true),
                    MenuItemView::Separator,
                    MenuItemView::Submenu {
                        label: "Layout".into(),
                        items: vec![command("rail.1", "Codex", Some("CmdOrCtrl+1"), true)],
                    },
                    MenuItemView::Submenu {
                        label: "Empty".into(),
                        items: vec![],
                    },
                ],
            ),
            menu_of(
                "go",
                "Go",
                vec![command("tab.next", "Next Tab", Some("Ctrl+Tab"), true)],
            ),
            menu_of(
                "help",
                "Help",
                vec![command("help.about", "About Theos Editor", None, true)],
            ),
        ],
    }
}

fn ids(menu: &PlanMenu) -> Vec<&str> {
    menu.items
        .iter()
        .filter_map(|item| match item {
            PlanItem::Command { id, .. } => Some(id.as_str()),
            _ => None,
        })
        .collect()
}

fn find<'a>(plan: &'a MenuPlan, id: &str) -> Option<&'a PlanMenu> {
    plan.menus.iter().find(|menu| menu.id == id)
}

// AC: CE-84.2
#[test]
fn the_app_menu_carries_about_and_quit_from_the_model() {
    let plan = menu::plan(&model());
    let app = plan.menus.first();
    assert_eq!(app.map(|m| m.id.as_str()), Some("app"));
    assert_eq!(
        app.map(|m| m.items.clone()),
        Some(vec![
            PlanItem::Command {
                id: "help.about".into(),
                label: "About Theos Editor".into(),
                accelerator: None,
                enabled: true,
            },
            PlanItem::Separator,
            PlanItem::Predefined(Predefined::Services),
            PlanItem::Predefined(Predefined::Hide),
            PlanItem::Predefined(Predefined::HideOthers),
            PlanItem::Predefined(Predefined::ShowAll),
            PlanItem::Separator,
            PlanItem::Command {
                id: "app.quit".into(),
                label: "Quit".into(),
                accelerator: Some("CmdOrCtrl+Q".into()),
                enabled: true,
            },
        ])
    );
}

// AC: CE-84.2
#[test]
fn settings_sits_in_the_app_menu_after_about_and_not_in_file() {
    let mut with = model();
    with.menus[0].items.insert(
        3,
        command("settings.open", "Settings…", Some("CmdOrCtrl+,"), true),
    );
    let plan = menu::plan(&with);
    let app = find(&plan, "app")
        .map(|m| m.items.as_slice())
        .unwrap_or_default();
    assert_eq!(app.get(1), Some(&PlanItem::Separator));
    assert_eq!(
        app.get(2),
        Some(&PlanItem::Command {
            id: "settings.open".into(),
            label: "Settings…".into(),
            accelerator: Some("CmdOrCtrl+,".into()),
            enabled: true,
        })
    );
    assert_eq!(app.get(3), Some(&PlanItem::Separator));
    assert_eq!(
        app.get(4),
        Some(&PlanItem::Predefined(Predefined::Services))
    );
    assert!(
        find(&plan, "file").is_some_and(|m| !ids(m).contains(&"settings.open")),
        "File does not carry Settings on macOS"
    );
}

// AC: CE-84.2
#[test]
fn without_the_model_the_app_menu_falls_back_to_the_predefined_about_and_quit() {
    let plan = menu::plan(&MenuModel::default());
    let order: Vec<&str> = plan.menus.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(order, ["app", "edit"]);
    let items = &plan.menus[0].items;
    assert_eq!(
        items.first(),
        Some(&PlanItem::Predefined(Predefined::About))
    );
    assert_eq!(items.last(), Some(&PlanItem::Predefined(Predefined::Quit)));
}

// AC: CE-84.2
#[test]
fn edit_is_tauris_built_in_menu_not_the_models() {
    let plan = menu::plan(&model());
    let edit = find(&plan, "edit");
    assert_eq!(
        edit.map(|m| m.items.clone()),
        Some(vec![
            PlanItem::Predefined(Predefined::Undo),
            PlanItem::Predefined(Predefined::Redo),
            PlanItem::Separator,
            PlanItem::Predefined(Predefined::Cut),
            PlanItem::Predefined(Predefined::Copy),
            PlanItem::Predefined(Predefined::Paste),
            PlanItem::Predefined(Predefined::SelectAll),
        ])
    );
    assert!(
        plan.menus
            .iter()
            .flat_map(ids)
            .all(|id| !id.starts_with("edit.")),
        "no edit.* command is built"
    );
}

// AC: CE-84.2
#[test]
fn file_view_go_and_help_follow_the_model_without_the_app_menus_items() {
    let plan = menu::plan(&model());
    let order: Vec<&str> = plan.menus.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(
        order,
        ["app", "file", "edit", "view", "go"],
        "Help ends empty and goes"
    );
    let file = find(&plan, "file");
    assert_eq!(
        file.map(ids),
        Some(vec!["project.open", "file.save", "tab.close"])
    );
    assert!(
        matches!(
            file.and_then(|m| m.items.last()),
            Some(PlanItem::Command { .. })
        ),
        "no separator is left dangling where Quit was"
    );
    let view = find(&plan, "view");
    let items = view.map(|m| m.items.as_slice()).unwrap_or_default();
    assert!(items.contains(&PlanItem::Submenu {
        label: "Empty".into(),
        enabled: false,
        items: vec![],
    }));
    assert!(matches!(
        items.get(2),
        Some(PlanItem::Submenu { label, enabled: true, items })
            if label == "Layout" && items.len() == 1
    ));
}

// AC: CE-84.2
#[test]
fn ids_labels_accelerators_and_enabled_states_equal_the_model() {
    let plan = menu::plan(&model());
    let file = find(&plan, "file");
    assert_eq!(
        file.and_then(|m| m.items.get(1)),
        Some(&PlanItem::Command {
            id: "file.save".into(),
            label: "Save".into(),
            accelerator: Some("CmdOrCtrl+S".into()),
            enabled: false,
        })
    );
    assert_eq!(find(&plan, "go").map(ids), Some(vec!["tab.next"]));
}

// AC: CE-84.2
// AC: CE-32.2
#[test]
fn the_plan_adds_no_accelerator_so_cmd_w_stays_with_the_webview() {
    let plan = menu::plan(&model());
    let file = find(&plan, "file");
    assert!(file.is_some_and(|m| m.items.contains(&PlanItem::Command {
        id: "tab.close".into(),
        label: "Close Tab".into(),
        accelerator: None,
        enabled: true,
    })));
    assert!(
        !plan
            .menus
            .iter()
            .flat_map(|m| &m.items)
            .any(|item| matches!(
                item,
                PlanItem::Command { accelerator: Some(a), .. } if a == "CmdOrCtrl+W"
            )),
        "nothing sits on Cmd+W"
    );
}

// AC: CE-84.2
#[test]
fn the_model_crosses_the_wire_as_the_ui_sends_it() -> Result<(), serde_json::Error> {
    let sent = json!({ "menus": [{ "id": "go", "label": "Go", "items": [
        { "kind": "command", "id": "tab.next", "label": "Next Tab", "accelerator": null,
          "enabled": true },
        { "kind": "separator" },
        { "kind": "submenu", "label": "More", "items": [] }
    ]}]});
    let model: MenuModel = serde_json::from_value(sent.clone())?;
    assert_eq!(serde_json::to_value(&model)?, sent);
    Ok(())
}

#[test]
fn installing_the_menu_keeps_the_builder() {
    // The menu is built only when the app is; on macOS that needs the main thread.
    let builder = menu::install(tauri::test::mock_builder());
    drop(builder);
}
