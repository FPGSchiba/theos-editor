//! The recorded IPC answers that the UI's page tests replay (spec §5.12): a fixed list of calls
//! on copies of the fixture projects, each written to `editor-ui/e2e/ipc/<name>.json`. A
//! checked-in file that differs, a missing one and an extra one fail; `UPDATE_BINDINGS=1` writes
//! them instead.
//!
//! Project roots become `<project>` with `/` separators, fractions are rounded to six places and
//! the app's version is `<version>`, so the files are the same on every OS and across releases.
//! A variant the app cannot be brought into here is derived from a real answer and says so in its
//! `derived` key. A call on another fixture than `editor-codex` names it in its `fixture` key;
//! such a recording answers a page test only when the test names it.

mod generated;
mod support;

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};
use support::{TestResult, app, app_with, call, copy_dir, copy_fixture, default_app};
use tauri::WebviewWindow;
use tauri::test::MockRuntime;
use theos_editor::AppState;
use theos_studio::Workspace;

/// The folder of the recordings, relative to the repository root.
const FOLDER: &str = "editor-ui/e2e/ipc";

/// The `limit` of every recorded search; the find field sends the same.
const LIMIT: u32 = 20;

/// The queries the page tests type: the variant's name and the query. `field-band` is the search
/// of the floor's `parent` link field before anything is typed.
const SEARCHES: [(&str, &str); 6] = [
    ("f04", "#f04"),
    ("clue", ":clue"),
    ("murmur", ":clue murmur"),
    ("mother-ilse", "Mother Ilse"),
    ("nokind", ":nokind"),
    ("field-band", ":band"),
];

/// The fixture the page tests open; recordings of other fixtures name theirs.
const MAIN: &str = "editor-codex";

/// The byte tests' corpus (P10's, copied for P12's CE-34.1 tests), relative to the repository
/// root; [`Project::corpus`] makes a project of it.
const CORPUS: &str = "editor-ui/e2e/bytes/corpus/records";

/// The name the corpus project's recordings carry in their `fixture` key.
const CORPUS_FIXTURE: &str = "editor-corpus";

/// The corpus project's `theos.toml`, which the corpus itself does not have.
const CORPUS_TOML: &str = r#"# Synthetic fixture (P10's corpus, copied for P12): not canon.
[project]
name           = "synthetic-editor-corpus"
kind           = "content"
schema_version = 1
"#;

/// The tabs of the Codex tree.
const TABS: [&str; 4] = ["where", "who", "lore", "things"];

/// The OS values of `app_info`.
const OSES: [&str; 3] = ["windows", "macos", "linux"];

type Window = WebviewWindow<MockRuntime>;
type Error = Box<dyn std::error::Error>;

/// A copy of a fixture project in a temporary folder, and the spellings of its root.
struct Project {
    temp: tempfile::TempDir,
    roots: Vec<String>,
    fixture: &'static str,
}

impl Project {
    fn copy(fixture: &'static str) -> Result<Project, Error> {
        let temp = tempfile::tempdir()?;
        copy_fixture(fixture, temp.path())?;
        Project::at(temp, fixture)
    }

    /// The project in `temp`, a copy of `fixture`.
    fn at(temp: tempfile::TempDir, fixture: &'static str) -> Result<Project, Error> {
        let mut roots = vec![
            temp.path().display().to_string(),
            std::path::absolute(temp.path())?.display().to_string(),
        ];
        let canonical = std::fs::canonicalize(temp.path())?.display().to_string();
        roots.push(canonical.trim_start_matches(r"\\?\").to_owned());
        roots.push(canonical);
        roots.sort_by_key(|root| std::cmp::Reverse(root.len()));
        roots.dedup();
        Ok(Project {
            temp,
            roots,
            fixture,
        })
    }

    /// A project made of the byte tests' corpus ([`CORPUS`]), copied byte for byte, with a
    /// `theos.toml` of its own: the corpus stays in one place, where the page tests read it.
    fn corpus() -> Result<Project, Error> {
        let temp = tempfile::tempdir()?;
        copy_dir(&generated::repo().join(CORPUS), temp.path())?;
        std::fs::write(temp.path().join("theos.toml"), CORPUS_TOML)?;
        Project::at(temp, CORPUS_FIXTURE)
    }

    /// The fixture's name when it is not [`MAIN`].
    fn other_fixture(&self) -> Option<&'static str> {
        (self.fixture != MAIN).then_some(self.fixture)
    }

    fn path(&self) -> &Path {
        self.temp.path()
    }

    /// `value` with the root replaced by `<project>`, `/` separators in the strings that held it,
    /// and fractions (search scores) rounded to six places, so a last-bit difference of the C
    /// library's `log` on another OS does not change the file.
    fn portable(&self, value: Value) -> Value {
        match value {
            Value::String(text) => Value::String(self.replace(text)),
            Value::Array(items) => {
                Value::Array(items.into_iter().map(|v| self.portable(v)).collect())
            }
            Value::Object(map) => Value::Object(
                map.into_iter()
                    .map(|(key, v)| (key, self.portable(v)))
                    .collect(),
            ),
            Value::Number(number) if !(number.is_i64() || number.is_u64()) => number
                .as_f64()
                .and_then(|fraction| serde_json::Number::from_f64((fraction * 1e6).round() / 1e6))
                .map_or(Value::Number(number), Value::Number),
            other => other,
        }
    }

    fn replace(&self, text: String) -> String {
        match self.roots.iter().find(|root| text.contains(root.as_str())) {
            Some(root) => text.replace(root.as_str(), "<project>").replace('\\', "/"),
            None => text,
        }
    }

    /// The app with this project open.
    fn open(&self) -> Result<(tauri::App<MockRuntime>, Window, Value), Error> {
        let (app, window) = app()?;
        let view = ok(&window, "project_open", self.args())?;
        Ok((app, window, view))
    }

    fn args(&self) -> Value {
        json!({ "path": self.path() })
    }
}

/// The answer of a call that must succeed.
fn ok(window: &Window, cmd: &str, args: Value) -> Result<Value, Error> {
    call(window, cmd, args).map_err(|error| format!("{cmd} failed: {error}").into())
}

/// A recording: `cmd` with `args` and its `answer`, how a derived variant was made, and the
/// fixture of a call on another one than [`MAIN`].
fn entry(
    cmd: &str,
    args: Value,
    answer: Result<Value, Value>,
    derived: Option<&str>,
    fixture: Option<&str>,
) -> serde_json::Map<String, Value> {
    let (result, value) = match answer {
        Ok(value) => ("ok", value),
        Err(value) => ("error", value),
    };
    let mut entry = serde_json::Map::new();
    entry.insert("cmd".to_owned(), Value::String(cmd.to_owned()));
    entry.insert("args".to_owned(), args);
    entry.insert("result".to_owned(), Value::String(result.to_owned()));
    entry.insert("value".to_owned(), value);
    if let Some(how) = derived {
        entry.insert("derived".to_owned(), Value::String(how.to_owned()));
    }
    if let Some(name) = fixture {
        entry.insert("fixture".to_owned(), Value::String(name.to_owned()));
    }
    entry
}

/// The recordings of one run, by file name.
#[derive(Default)]
struct Recordings(BTreeMap<String, String>);

impl Recordings {
    /// Records `cmd` with `args` and its `answer` as `<name>.json`; `derived` says how a
    /// derived variant was made.
    fn add(
        &mut self,
        name: &str,
        cmd: &str,
        args: Value,
        answer: Result<Value, Value>,
        derived: Option<&str>,
    ) -> Result<(), Error> {
        self.insert(name, &entry(cmd, args, answer, derived, None))
    }

    /// Keeps `entry` as `<name>.json`.
    fn insert(&mut self, name: &str, entry: &serde_json::Map<String, Value>) -> Result<(), Error> {
        let text = serde_json::to_string_pretty(entry)? + "\n";
        if self.0.insert(format!("{name}.json"), text).is_some() {
            return Err(format!("two recordings are named {name}").into());
        }
        Ok(())
    }

    /// Calls `cmd` on `project`'s app and records it, naming the fixture when it is not [`MAIN`].
    fn call(
        &mut self,
        project: &Project,
        window: &Window,
        name: &str,
        cmd: &str,
        args: Value,
    ) -> Result<(), Error> {
        let answer = ok(window, cmd, args.clone())?;
        let entry = entry(
            cmd,
            project.portable(args),
            Ok(project.portable(answer)),
            None,
            project.other_fixture(),
        );
        self.insert(name, &entry)
    }

    /// Compares every recording with its checked-in file, and fails on a file no call writes;
    /// when updating, writes them and removes the others.
    fn check(&self) -> Result<(), Error> {
        let folder = generated::repo().join(FOLDER);
        let mut problems = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&folder) {
            for entry in entries {
                let name = entry?.file_name().to_string_lossy().into_owned();
                if !self.0.contains_key(&name) {
                    if generated::updating() {
                        std::fs::remove_file(folder.join(&name))?;
                    } else {
                        problems.push(format!(
                            "{FOLDER}/{name} is written by no call: remove it or run \
                             `UPDATE_BINDINGS=1 cargo test -p theos-editor recordings`"
                        ));
                    }
                }
            }
        }
        for (name, text) in &self.0 {
            if let Err(problem) = generated::check(&format!("{FOLDER}/{name}"), text, "recordings")
            {
                problems.push(problem);
            }
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems.join("\n").into())
        }
    }
}

/// `app_info` once per OS. The OS, the version and the `engine` flag are set, so the files are
/// the same on every machine, release and feature set.
fn app_info(recordings: &mut Recordings) -> Result<(), Error> {
    let (_app, window) = default_app()?;
    let info = ok(&window, "app_info", json!({}))?;
    for os in OSES {
        let mut value = info.clone();
        value["os"] = json!(os);
        value["version"] = json!("<version>");
        value["engine"] = json!(false);
        let how = format!(
            "app_info with os `{os}`, the version as `<version>` and engine off, as the app \
             answers on that OS without the engine feature"
        );
        recordings.add(
            &format!("app_info-{os}"),
            "app_info",
            json!({}),
            Ok(value),
            Some(&how),
        )?;
    }
    Ok(())
}

/// Sets the About "Version" row of a `settings_view` answer to `<version>`, like `app_info`, so
/// the recordings stay the same across releases. Panics if the row is missing.
fn settings_version_as_placeholder(mut view: Value) -> Value {
    fn walk(value: &mut Value) -> bool {
        match value {
            Value::Object(map) => {
                if map.get("kind") == Some(&json!("about"))
                    && map.get("label") == Some(&json!("Version"))
                {
                    map.insert("value".to_owned(), json!("<version>"));
                    return true;
                }
                map.values_mut().any(walk)
            }
            Value::Array(items) => items.iter_mut().any(walk),
            _ => false,
        }
    }
    assert!(walk(&mut view), "settings_view has no About Version row");
    view
}

/// The project, its tree tabs, every record and the page tests' searches.
fn codex(recordings: &mut Recordings) -> Result<(), Error> {
    let project = Project::copy(MAIN)?;
    let records: Vec<(String, String)> = {
        let workspace = Workspace::open(project.path())?;
        let records = workspace.index().records()?;
        records
            .into_iter()
            .map(|record| (record.id, record.path))
            .collect()
    };
    let (_app, window, view) = project.open()?;
    let args = project.portable(project.args());
    let view = project.portable(view);
    recordings.add(
        "project_open",
        "project_open",
        args.clone(),
        Ok(view.clone()),
        None,
    )?;
    let mut held = view;
    held["in_memory"] = json!(true);
    recordings.add(
        "project_open-in-memory",
        "project_open",
        args,
        Ok(held),
        Some("project_open with in_memory set, as when another program holds the cache"),
    )?;
    recordings.call(&project, &window, "codex_tabs", "codex_tabs", json!({}))?;
    for tab in TABS {
        let name = format!("codex_tree-{tab}");
        recordings.call(
            &project,
            &window,
            &name,
            "codex_tree",
            json!({ "tab": tab }),
        )?;
    }
    // The UI sends the path of the row, chip or hit it opens.
    for (id, path) in &records {
        let name = format!("record_view-{id}");
        let args = json!({ "id": id, "path": path });
        recordings.call(&project, &window, &name, "record_view", args)?;
    }
    // A record tab opens its editing session in every mode (P12 ruling R34): `record_open` and
    // the first `record_draft` of every record; [`manuscript`] records those of [`OPENED`].
    for (id, path) in &records {
        if OPENED.iter().any(|(opened, _)| opened == id) {
            continue;
        }
        sessions_named(recordings, &project, &window, id, path)?;
    }
    for (slug, query) in SEARCHES {
        let name = format!("codex_search-{slug}");
        let args = json!({ "query": query, "limit": LIMIT });
        recordings.call(&project, &window, &name, "codex_search", args)?;
    }
    Ok(())
}

/// `record_open` of the file `path`, as `record_open-<name>`, and `record_draft` of its text, as
/// `record_draft-<name>`.
fn sessions_named(
    recordings: &mut Recordings,
    project: &Project,
    window: &Window,
    name: &str,
    path: &str,
) -> Result<(), Error> {
    let args = json!({ "path": path });
    let answer = ok(window, "record_open", args.clone())?;
    let text = string_of(&answer, "text")?.to_owned();
    recordings.call(
        project,
        window,
        &format!("record_open-{name}"),
        "record_open",
        args,
    )?;
    let args = json!({ "path": path, "text": text });
    recordings.call(
        project,
        window,
        &format!("record_draft-{name}"),
        "record_draft",
        args,
    )
}

/// The edge states: the last project and none, no command-line argument, a folder that is not a
/// project, a focus sync after a change and after a removal, a Reload after a change, an empty tab.
fn edges(recordings: &mut Recordings) -> Result<(), Error> {
    let (_app, window) = app()?;
    let none = ok(&window, "project_last", json!({}))?;
    recordings.add(
        "project_last-none",
        "project_last",
        json!({}),
        Ok(none),
        None,
    )?;

    let data = tempfile::tempdir()?;
    let project = Project::copy(MAIN)?;
    let (_app, window) = app_with(AppState::new(Some(data.path().to_path_buf())))?;
    ok(&window, "project_open", project.args())?;
    recordings.call(&project, &window, "project_last", "project_last", json!({}))?;

    recordings.call(
        &project,
        &window,
        "project_argument-none",
        "project_argument",
        json!({}),
    )?;
    let world = json!({ "path": project.path().join("world") });
    let refused = call(&window, "project_open", world.clone());
    let refused = refused.err().ok_or("a folder without theos.toml opened")?;
    recordings.add(
        "project_open-not-a-project",
        "project_open",
        project.portable(world),
        Err(project.portable(refused)),
        None,
    )?;

    let project = Project::copy(MAIN)?;
    let (_app, window, _) = project.open()?;
    let tower = project.path().join("world/tower.md");
    let text = std::fs::read_to_string(&tower)? + "\nA synthetic line added by the recorder.\n";
    std::fs::write(&tower, text)?;
    recordings.call(
        &project,
        &window,
        "project_sync-changed",
        "project_sync",
        json!({ "reason": "focus" }),
    )?;

    let project = Project::copy(MAIN)?;
    let (_app, window, _) = project.open()?;
    let tower = project.path().join("world/tower.md");
    let text = std::fs::read_to_string(&tower)?
        + "
A synthetic line added by the recorder.
";
    std::fs::write(&tower, text)?;
    recordings.call(
        &project,
        &window,
        "project_sync-reload",
        "project_sync",
        json!({ "reason": "reload" }),
    )?;

    let project = Project::copy(MAIN)?;
    let (_app, window, _) = project.open()?;
    std::fs::remove_file(project.path().join("lore/clues/C-032.md"))?;
    recordings.call(
        &project,
        &window,
        "project_sync-removed",
        "project_sync",
        json!({ "reason": "focus" }),
    )?;

    let project = Project::copy("empty")?;
    let (_app, window, _) = project.open()?;
    let args = json!({ "tab": "who" });
    recordings.call(
        &project,
        &window,
        "codex_tree-who-empty",
        "codex_tree",
        args,
    )?;
    Ok(())
}

/// The Where tab and the pages of a project whose two files have one id: each file's, and the
/// tower's, which both files link to.
fn duplicate_id(recordings: &mut Recordings) -> Result<(), Error> {
    let project = Project::copy("duplicate-id")?;
    let (_app, window, _) = project.open()?;
    recordings.call(
        &project,
        &window,
        "codex_tree-where-duplicate-id",
        "codex_tree",
        json!({ "tab": "where" }),
    )?;
    for (name, path) in [
        ("one", "world/synthetic-twin.md"),
        ("two", "world/synthetic-copy/synthetic-twin.md"),
    ] {
        sessions_named(
            recordings,
            &project,
            &window,
            &format!("synthetic-twin-{name}"),
            path,
        )?;
        recordings.call(
            &project,
            &window,
            &format!("record_view-synthetic-twin-{name}"),
            "record_view",
            json!({ "id": "synthetic-twin", "path": path }),
        )?;
    }
    recordings.call(
        &project,
        &window,
        "record_view-tower-duplicate-id",
        "record_view",
        json!({ "id": "tower", "path": "world/tower.md" }),
    )
}

/// The files the manuscript editor opens: variant name and project-relative path.
const OPENED: [(&str, &str); 3] = [
    ("f04-choir-hall", "world/hearth/f04-choir-hall.md"),
    ("S-004", "story/scripts/S-004.md"),
    (
        "mother-ilse",
        "people/hearth-folk/fates-cult/mother-ilse.md",
    ),
];

/// The UTF-16 offset of the end of the first `needle` in `text`.
fn end_of(text: &str, needle: &str) -> Result<usize, Error> {
    let at = text.find(needle).ok_or("the text lacks the needle")?;
    Ok(text[..at + needle.len()].encode_utf16().count())
}

/// The text of `answer`, which a `record_open` gave.
fn string_of<'a>(answer: &'a Value, key: &str) -> Result<&'a str, Error> {
    answer[key]
        .as_str()
        .ok_or_else(|| format!("no `{key}` in {answer}").into())
}

/// The manuscript editor's commands: each opened file, its draft and the draft variants, the
/// suggestions, a save with its undo, and the merge.
fn manuscript(recordings: &mut Recordings) -> Result<(), Error> {
    let project = Project::copy(MAIN)?;
    let (_app, window, _) = project.open()?;
    let mut texts = BTreeMap::new();
    let mut bases = BTreeMap::new();
    for (id, path) in OPENED {
        let args = json!({ "path": path });
        let answer = ok(&window, "record_open", args.clone())?;
        texts.insert(id, string_of(&answer, "text")?.to_owned());
        bases.insert(id, string_of(&answer, "base")?.to_owned());
        recordings.call(
            &project,
            &window,
            &format!("record_open-{id}"),
            "record_open",
            args,
        )?;
    }
    for (id, path) in OPENED {
        let args = json!({ "path": path, "text": texts[id] });
        recordings.call(
            &project,
            &window,
            &format!("record_draft-{id}"),
            "record_draft",
            args,
        )?;
    }
    let (floor, floor_path) = (&texts["f04-choir-hall"], OPENED[0].1);
    let dangling = floor.replacen("have turned", "have [[nowhere]] turned", 1);
    let args = json!({ "path": floor_path, "text": dangling });
    recordings.call(
        &project,
        &window,
        "record_draft-dangling",
        "record_draft",
        args,
    )?;
    let devword = floor.replacen("Hum with me", "Do a playtest with me", 1);
    let args = json!({ "path": floor_path, "text": devword });
    recordings.call(
        &project,
        &window,
        "record_draft-devword",
        "record_draft",
        args,
    )?;
    let design_note = format!("{floor}\nDesign note: a synthetic remark.");
    let args = json!({ "path": floor_path, "text": design_note });
    recordings.call(
        &project,
        &window,
        "record_draft-design-note",
        "record_draft",
        args,
    )?;

    let (script, script_path) = (&texts["S-004"], OPENED[1].1);
    let at = script.replacen("at:: [[f04-choir-hall]]", "at:: [[f0", 1);
    let offset = end_of(&at, "at:: [[f0")?;
    let args = json!({ "path": script_path, "text": at, "offset": offset, "query": "f0" });
    recordings.call(
        &project,
        &window,
        "record_suggest-at",
        "record_suggest",
        args,
    )?;
    let prose = floor.replacen("have turned", "have [[f0 turned", 1);
    let offset = end_of(&prose, "have [[f0")?;
    let args = json!({ "path": floor_path, "text": prose, "offset": offset, "query": "f0" });
    recordings.call(
        &project,
        &window,
        "record_suggest-prose",
        "record_suggest",
        args,
    )?;

    patches(recordings, &project, &window, floor, floor_path)?;

    let word = floor.replacen("have turned", "have quietly turned", 1);
    let args = json!({ "path": floor_path, "base": bases["f04-choir-hall"], "text": word });
    recordings.call(&project, &window, "record_save-word", "record_save", args)?;
    let args = json!({ "path": floor_path });
    recordings.call(&project, &window, "record_undo", "record_undo", args)?;

    let args = json!({ "base": "a\nb\nc\n", "mine": "A\nb\nc\n", "theirs": "a\nb\nC\n" });
    recordings.call(
        &project,
        &window,
        "record_merge-clean",
        "record_merge",
        args,
    )?;
    let args = json!({ "base": "a\n", "mine": "x\n", "theirs": "y\n" });
    recordings.call(
        &project,
        &window,
        "record_merge-conflicts",
        "record_merge",
        args,
    )
}

/// The side panel's patches of the floor (spec §5.6): the variant's name and its ops. Each patch
/// is recorded with the draft of the text it gives, so the panel's rows follow it.
fn patch_ops() -> [(&'static str, Value); 2] {
    [
        (
            "status-canon",
            json!([{ "op": "set", "key": "status", "value": { "type": "text", "value": "canon" } }]),
        ),
        (
            "add-tags",
            json!([{ "op": "set", "key": "tags", "value": { "type": "list", "value": ["synthetic-tag"] } }]),
        ),
    ]
}

/// `record_patch` of the floor's text with each of [`patch_ops`], and `record_draft` of the result.
fn patches(
    recordings: &mut Recordings,
    project: &Project,
    window: &Window,
    floor: &str,
    floor_path: &str,
) -> Result<(), Error> {
    for (variant, ops) in patch_ops() {
        let args = json!({ "path": floor_path, "text": floor, "ops": ops });
        let patched = ok(window, "record_patch", args.clone())?;
        let patched = patched
            .as_str()
            .ok_or("record_patch gave no text")?
            .to_owned();
        let name = format!("record_patch-{variant}");
        recordings.call(project, window, &name, "record_patch", args)?;
        let args = json!({ "path": floor_path, "text": patched });
        let name = format!("record_draft-{variant}");
        recordings.call(project, window, &name, "record_draft", args)?;
    }
    Ok(())
}

/// The project-relative paths of the `.md` files under `root`, `/`-separated and sorted.
fn markdown_files(root: &Path, under: &str, into: &mut Vec<String>) -> Result<(), Error> {
    for entry in std::fs::read_dir(root.join(under))? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "a non-UTF-8 file name")?;
        let path = if under.is_empty() {
            name
        } else {
            format!("{under}/{name}")
        };
        if entry.file_type()?.is_dir() {
            markdown_files(root, &path, into)?;
        } else if Path::new(&path)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        {
            into.push(path);
        }
    }
    into.sort();
    Ok(())
}

/// The first draft of every file of the byte tests' corpus (CE-34.1 with the widgets drawn):
/// `record_draft` of the text `record_open` gives, as `record_draft-corpus-<path>`, the path's
/// `/` turned into `-` and its `.md` left out.
fn corpus_drafts(recordings: &mut Recordings) -> Result<(), Error> {
    let project = Project::corpus()?;
    let (_app, window, _) = project.open()?;
    let mut paths = Vec::new();
    markdown_files(project.path(), "", &mut paths)?;
    for path in paths {
        let opened = ok(&window, "record_open", json!({ "path": path }))?;
        let args = json!({ "path": path, "text": string_of(&opened, "text")? });
        let name = format!(
            "record_draft-corpus-{}",
            path.trim_end_matches(".md").replace('/', "-")
        );
        recordings.call(&project, &window, &name, "record_draft", args)?;
    }
    Ok(())
}

/// The Start screen's commands. The state file is in a temporary folder. The machine card and the
/// time of the last open depend on the computer and the clock, so they are set, and the files
/// say so.
fn start(recordings: &mut Recordings) -> Result<(), Error> {
    const GIT: &str = "2.50.0";
    const OPENED_AT: u64 = 1_700_000_000;
    let how = format!(
        "start_view with the machine as git {GIT}, no ComfyUI, no LLM endpoint and the engine off, and the last open at {OPENED_AT}, since those depend on the computer"
    );
    let steady = |mut view: Value| {
        view["machine"] = json!({ "git": GIT, "comfyui": null, "llm": false, "engine": false });
        for list in ["pinned", "recent"] {
            for row in view[list].as_array_mut().into_iter().flatten() {
                row["opened_at"] = json!(OPENED_AT);
            }
        }
        view
    };
    let data = tempfile::tempdir()?;
    let project = Project::copy(MAIN)?;
    let (_app, window) = support::app_with(AppState::new(Some(data.path().to_path_buf())))?;
    ok(&window, "project_open", project.args())?;
    recordings.call(
        &project,
        &window,
        "project_close",
        "project_close",
        json!({}),
    )?;
    let view = steady(ok(&window, "start_view", json!({}))?);
    recordings.insert(
        "start_view",
        &entry(
            "start_view",
            json!({}),
            Ok(project.portable(view)),
            Some(&how),
            project.other_fixture(),
        ),
    )?;
    // The same list after the folder is gone: a real answer, with the time set.
    let gone = Project::copy(MAIN)?;
    ok(&window, "project_open", gone.args())?;
    ok(&window, "recent_remove", project.args())?;
    ok(&window, "project_close", json!({}))?;
    std::fs::remove_dir_all(gone.path())?;
    let view = steady(ok(&window, "start_view", json!({}))?);
    recordings.insert(
        "start_view-missing",
        &entry(
            "start_view",
            json!({}),
            Ok(gone.portable(view)),
            Some(&how),
            gone.other_fixture(),
        ),
    )?;
    Ok(())
}

/// New project, adopt a folder and a game project that does not open, in scratch folders.
fn new_projects(recordings: &mut Recordings) -> Result<(), Error> {
    let data = tempfile::tempdir()?;
    let (_app, window) = support::app_with(AppState::new(Some(data.path().to_path_buf())))?;
    let scratch = Project::copy("empty")?;
    let spec = json!({ "name": "Fresh", "kind": "content", "parts": ["maps"],
        "start": "skeleton", "git": false, "remote": null });
    recordings.call(
        &scratch,
        &window,
        "project_manifest",
        "project_manifest",
        json!({ "spec": spec }),
    )?;
    let mut created = ok(
        &window,
        "project_create",
        json!({ "location": scratch.path(), "spec": spec }),
    )?;
    // Whether the hook was installed depends on whether `theos` is built beside the tests.
    created["hook_installed"] = json!(false);
    let how_created = "project_create with `hook_installed` false: git is off in this call, so no hook is installed";
    recordings.insert(
        "project_create",
        &entry(
            "project_create",
            scratch.portable(json!({ "location": scratch.path(), "spec": spec })),
            Ok(scratch.portable(created)),
            Some(how_created),
            scratch.other_fixture(),
        ),
    )?;
    let plain = scratch.path().join("plain");
    std::fs::create_dir(&plain)?;
    recordings.call(
        &scratch,
        &window,
        "project_adopt",
        "project_adopt",
        json!({ "folder": plain, "name": "Plain", "parts": [] }),
    )?;

    // A game project does not open.
    let game = Project::copy("empty")?;
    std::fs::write(
        game.path().join("theos.toml"),
        "[project]
name = \"synthetic-game\"
kind = \"game\"
schema_version = 1
",
    )?;
    let error = call(&window, "project_open", game.args())
        .err()
        .ok_or("a game project opened")?;
    let how_game =
        "project_open on a copy of the `empty` fixture whose theos.toml says `kind = \"game\"`";
    recordings.insert(
        "project_open-needs-engine",
        &entry(
            "project_open",
            game.portable(game.args()),
            Err(game.portable(error)),
            Some(how_game),
            game.other_fixture(),
        ),
    )
}

/// `value` with the folder `root` replaced by `<config>` and `/` separators in the strings that
/// held it.
fn under(root: &str, value: Value) -> Value {
    match value {
        Value::String(text) if text.contains(root) => {
            Value::String(text.replace(root, "<config>").replace('\\', "/"))
        }
        Value::Array(items) => Value::Array(items.into_iter().map(|v| under(root, v)).collect()),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, v)| (key, under(root, v)))
                .collect(),
        ),
        other => other,
    }
}

/// The id of the first configurable rule in a `settings_view` answer.
fn configurable_rule(view: &Value) -> Option<String> {
    view["pages"].as_array()?.iter().find_map(|page| {
        page["rows"].as_array()?.iter().find_map(|row| {
            let configurable = row["kind"] == "rule" && row["class"] == "configurable";
            configurable.then(|| row["id"].as_str().map(str::to_owned))?
        })
    })
}

/// The theme read of the app's start, on a config folder whose user file holds the theme.
fn settings_theme(recordings: &mut Recordings) -> Result<(), Error> {
    keyring_core::set_default_store(keyring_core::mock::Store::new()?);
    let config = tempfile::tempdir()?;
    std::fs::write(
        config.path().join("settings.toml"),
        "[appearance]
theme = \"grid-light\"
",
    )?;
    let state = AppState::new(None).with_config_folder(Some(config.path().to_path_buf()));
    let (_app, window) = support::app_with(state)?;
    let theme = ok(&window, "settings_theme", json!({}))?;
    recordings.add(
        "settings_theme",
        "settings_theme",
        json!({}),
        Ok(theme),
        None,
    )
}

/// The settings commands, on a copy of the fixture with one value from each layer: the theme in
/// the user file (in a temporary config folder) and a rule severity in the project file. The
/// credential store is the mock one, so no secret reaches this computer's.
fn settings(recordings: &mut Recordings) -> Result<(), Error> {
    keyring_core::set_default_store(keyring_core::mock::Store::new()?);
    let config = tempfile::tempdir()?;
    std::fs::write(
        config.path().join("settings.toml"),
        "[appearance]
theme = \"grid-light\"
",
    )?;
    let state = || AppState::new(None).with_config_folder(Some(config.path().to_path_buf()));
    let root = config.path().display().to_string();
    let portable = |project: &Project, value: Value| under(&root, project.portable(value));
    let project = Project::copy(MAIN)?;
    let (_app, window) = support::app_with(state())?;
    ok(&window, "project_open", project.args())?;
    let plain = ok(&window, "settings_view", json!({}))?;
    let rule = configurable_rule(&plain).ok_or("no configurable rule")?;
    std::fs::create_dir_all(project.path().join(".theos"))?;
    std::fs::write(
        project.path().join(".theos/settings.toml"),
        format!(
            "[validate.severity]
\"{rule}\" = \"warning\"
"
        ),
    )?;
    let record = |recordings: &mut Recordings,
                  name: &str,
                  cmd: &str,
                  args: Value,
                  answer: Result<Value, Value>|
     -> Result<(), Error> {
        let answer = answer
            .map(|v| portable(&project, v))
            .map_err(|v| portable(&project, v));
        recordings.add(name, cmd, portable(&project, args), answer, None)
    };
    let view = settings_version_as_placeholder(ok(&window, "settings_view", json!({}))?);
    record(
        recordings,
        "settings_view",
        "settings_view",
        json!({}),
        Ok(view),
    )?;

    let (_bare, window) = support::app_with(state())?;
    let view = settings_version_as_placeholder(ok(&window, "settings_view", json!({}))?);
    record(
        recordings,
        "settings_view-no-project",
        "settings_view",
        json!({}),
        Ok(view),
    )?;

    let args = json!({ "scope": "user", "key": "appearance.theme", "value": "grid-noir" });
    let answer = call(&window, "settings_set", args.clone());
    record(recordings, "settings_set", "settings_set", args, answer)?;

    let args = json!({ "scope": "project", "key": "appearance.theme", "value": "grid-noir" });
    let (_open, window) = support::app_with(state())?;
    ok(&window, "project_open", project.args())?;
    let answer = call(&window, "settings_set", args.clone());
    record(
        recordings,
        "settings_set-not-allowed",
        "settings_set",
        args,
        answer,
    )?;

    let args = json!({ "rule": "lore/never-confirm", "severity": "warning" });
    let answer = call(&window, "settings_rule", args.clone());
    record(
        recordings,
        "settings_rule-guardrail",
        "settings_rule",
        args,
        answer,
    )?;

    let args = json!({ "rule": "lore/never-confirm" });
    let answer = call(&window, "settings_rule_reset", args.clone());
    record(
        recordings,
        "settings_rule_reset-guardrail",
        "settings_rule_reset",
        args,
        answer,
    )?;

    let args = json!({ "rule": rule });
    let answer = call(&window, "settings_rule_reset", args.clone());
    record(
        recordings,
        "settings_rule_reset",
        "settings_rule_reset",
        args,
        answer,
    )?;

    let args = json!({ "key": "llm.api_key", "value": "sk-synthetic" });
    let answer = call(&window, "secret_set", args.clone());
    record(recordings, "secret_set", "secret_set", args, answer)
}

#[test]
fn ipc_recordings_are_current() -> TestResult {
    let mut recordings = Recordings::default();
    app_info(&mut recordings)?;
    codex(&mut recordings)?;
    edges(&mut recordings)?;
    duplicate_id(&mut recordings)?;
    manuscript(&mut recordings)?;
    corpus_drafts(&mut recordings)?;
    start(&mut recordings)?;
    new_projects(&mut recordings)?;
    settings(&mut recordings)?;
    settings_theme(&mut recordings)?;
    recordings.check()
}
