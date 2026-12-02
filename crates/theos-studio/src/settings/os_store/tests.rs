use super::{SERVICE, Secrets, secret_lines};
use crate::settings::resolve::{Layered, load};
use crate::settings::view::{RowView, SecretState, SettingRow, SettingsView, view};
use crate::settings::{Layer, PAGES, SettingsError};

fn use_mock_store() {
    keyring_core::set_default_store(keyring_core::mock::Store::new().unwrap());
}

fn build(user: &str, project: &str) -> (tempfile::TempDir, Layered) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("proj/.theos")).unwrap();
    std::fs::write(dir.path().join("settings.toml"), user).unwrap();
    std::fs::write(dir.path().join("proj/.theos/settings.toml"), project).unwrap();
    let l = load(Some(dir.path()), Some(&dir.path().join("proj"))).unwrap();
    (dir, l)
}

fn parts() -> Vec<String> {
    PAGES
        .iter()
        .filter_map(|p| p.part.map(str::to_string))
        .collect()
}

fn key_row(v: &SettingsView) -> &SettingRow {
    v.pages
        .iter()
        .flat_map(|p| &p.rows)
        .find_map(|r| match r {
            RowView::Setting(s) if s.key == "llm.api_key" => Some(s),
            _ => None,
        })
        .unwrap()
}

// AC: CE-39.3
#[test]
fn set_stores_in_the_store_not_in_a_file() {
    use_mock_store();
    let (dir, l) = build("[llm]\nendpoint = \"x\"\n", "");
    let user = dir.path().join("settings.toml");
    let project = dir.path().join("proj/.theos/settings.toml");
    let (before_user, before_project) = (
        std::fs::read(&user).unwrap(),
        std::fs::read(&project).unwrap(),
    );
    Secrets::set("llm.api_key", "sk-secret").unwrap();
    assert_eq!(std::fs::read(&user).unwrap(), before_user);
    assert_eq!(std::fs::read(&project).unwrap(), before_project);
    let v = view(&l, &parts(), &Secrets);
    let row = key_row(&v);
    assert_eq!(row.secret_set, Some(true));
    assert_eq!(row.value, None);
    assert!(!serde_json::to_string(&v).unwrap().contains("sk-secret"));
    let entry = keyring_core::Entry::new(SERVICE, "llm.api_key").unwrap();
    assert_eq!(entry.get_password().unwrap(), "sk-secret");
}

// AC: CE-39.3
#[test]
fn clear_removes() {
    use_mock_store();
    Secrets::clear("llm.api_key").unwrap();
    Secrets::set("llm.api_key", "sk-secret").unwrap();
    assert_eq!(Secrets.is_set("llm.api_key"), Some(true));
    Secrets::clear("llm.api_key").unwrap();
    assert_eq!(Secrets.is_set("llm.api_key"), Some(false));
    Secrets::clear("llm.api_key").unwrap();
}

// AC: CE-39.3
#[test]
fn non_secret_key_refused() {
    use_mock_store();
    assert!(matches!(
        Secrets::set("llm.endpoint", "x"),
        Err(SettingsError::Type { .. })
    ));
    assert!(matches!(
        Secrets::clear("llm.endpoint"),
        Err(SettingsError::Type { .. })
    ));
    assert!(matches!(
        Secrets::set("nope.nothing", "x"),
        Err(SettingsError::Unknown { .. })
    ));
}

// AC: CE-39.3
#[test]
fn without_a_store_nothing_is_available() {
    keyring_core::unset_default_store();
    assert!(!Secrets::available());
    assert_eq!(Secrets.is_set("llm.api_key"), None);
    assert!(Secrets::set("llm.api_key", "x").is_err());
    use_mock_store();
    assert!(Secrets::available());
}

// AC: CE-39.3
#[test]
fn secret_in_a_file_is_a_problem_and_masked() {
    use_mock_store();
    let spellings = [
        "[llm]\napi_key = \"sk-plain\"\n",
        "llm = { api_key = \"sk-plain\" }\n",
        "[llm]\napi_key = \"\"\"\nsk-plain\nmore\n\"\"\"\n",
    ];
    for text in spellings {
        let (_d, l) = build(text, "");
        assert_eq!(
            secret_lines(&l),
            vec![(Layer::User, "llm.api_key".to_string())],
            "{text}"
        );
        let v = view(&l, &parts(), &Secrets);
        let row = key_row(&v);
        assert!(
            row.problems
                .iter()
                .any(|p| p == "API keys live in the OS credential store; remove this line"),
            "{text}: {:?}",
            row.problems
        );
        assert_eq!(row.value, None);
        let json = serde_json::to_string(&v).unwrap();
        assert!(
            !json.contains("sk-plain") && !json.contains("more"),
            "{json}"
        );
        let raw = v.raw_user.unwrap();
        assert!(raw.contains("«hidden»"), "{raw}");
    }
    let (_d, l) = build("[llm]\napi_key = \"sk-plain\"\nendpoint = \"x\"\n", "");
    let raw = view(&l, &parts(), &Secrets).raw_user.unwrap();
    assert_eq!(raw, "[llm]\napi_key = «hidden»\nendpoint = \"x\"\n");
    let (_d, l) = build("", "[llm]\napi_key = \"sk-proj\"\n");
    assert_eq!(
        secret_lines(&l),
        vec![(Layer::Project, "llm.api_key".to_string())]
    );
    let json = serde_json::to_string(&view(&l, &parts(), &Secrets)).unwrap();
    assert!(!json.contains("sk-proj"));
}
