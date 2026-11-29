//! A project with a style kind: P26 registers none yet, so the tests add one by hand.

use tempfile::TempDir;

use crate::Workspace;
use theos_content::kinds::IdRule;
use theos_content::{
    BodyGrammar, FieldSpec, FieldType, Index, KindRegistry, KindSpec, Placement, Project, parts,
};

/// The built-in registry plus a `style` kind with the field `state` (`draft` or `locked`).
fn registry_with_style() -> Result<KindRegistry, Box<dyn std::error::Error>> {
    let field = |key, ty| FieldSpec {
        key,
        ty,
        required: true,
    };
    let mut registry = parts::builtin()?;
    registry.register(
        "test",
        KindSpec {
            name: "style",
            id: IdRule {
                pattern: "^[a-z0-9]+(-[a-z0-9]+)*$",
                says: "a slug",
            },
            placement: Placement::Flat("style"),
            fields: vec![
                field("id", FieldType::Id),
                field("kind", FieldType::KindName),
                field("state", FieldType::Enum(&["draft", "locked"])),
            ],
            body: BodyGrammar::PROSE,
            checks: Vec::new(),
        },
    )?;
    Ok(registry)
}

/// A workspace (index in memory) on a project with the styles `style/voice.md` (locked) and
/// `style/draft.md` (draft), whose registry adds the style kind.
pub(crate) fn style_workspace() -> Result<(TempDir, Workspace), Box<dyn std::error::Error>> {
    let (dir, registry, _index) = style_index()?;
    let workspace = Workspace::with_registry(dir.path(), registry)?;
    Ok((dir, workspace))
}

/// A project with the styles `style/voice.md` (locked) and `style/draft.md` (draft), its
/// registry and its synced index.
pub(crate) fn style_index() -> Result<(TempDir, KindRegistry, Index), Box<dyn std::error::Error>> {
    let registry = registry_with_style()?;
    let dir = tempfile::tempdir()?;
    std::fs::write(
        dir.path().join("theos.toml"),
        "[project]\nname = \"synthetic\"\nkind = \"content\"\nschema_version = 1\n",
    )?;
    std::fs::create_dir_all(dir.path().join("style"))?;
    for (name, state) in [("voice", "locked"), ("draft", "draft")] {
        std::fs::write(
            dir.path().join(format!("style/{name}.md")),
            format!("---\nid: {name}\nkind: style\nstate: {state}\n---\nText\n"),
        )?;
    }
    let project = Project::open(dir.path())?;
    let mut index = Index::in_memory(&project, &registry)?;
    index.sync()?;
    Ok((dir, registry, index))
}
