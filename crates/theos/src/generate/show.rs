//! `theos gen list` and `theos gen describe`.

use std::io::Write;

use anyhow::Context;
use theos_studio::Workspace;
use theos_studio::generate::{Registry, catalogue};
use theos_studio::views::generate::CatalogueView;

use crate::output;

/// Prints every generator of the project with what it reports about itself.
pub(crate) fn list(workspace: &Workspace, json: bool, out: &mut impl Write) -> anyhow::Result<()> {
    let registry = Registry::for_workspace(workspace)?;
    let entries = catalogue(&registry);
    if json {
        return output::json(out, &CatalogueView::new(&entries));
    }
    let rows: Vec<Vec<String>> = entries
        .iter()
        .map(|entry| {
            let about = match &entry.describe {
                Ok(d) => format!("{} {}, {} recipes", d.name, d.version, d.recipes.len()),
                Err(message) => format!("unavailable: {message}"),
            };
            vec![
                entry.id.clone(),
                entry.adapter.clone(),
                entry.produces.join(","),
                about,
            ]
        })
        .collect();
    write!(out, "{}", output::columns(&rows)).context("cannot write the output")
}

/// Prints one generator with its recipes and their inputs.
pub(crate) fn describe(
    workspace: &Workspace,
    generator: &str,
    json: bool,
    out: &mut impl Write,
) -> anyhow::Result<()> {
    let registry = Registry::for_workspace(workspace)?;
    let description = registry.get(generator)?.describe()?;
    if json {
        return output::json(out, &description);
    }
    let notes = if description.accepts_notes {
        "yes"
    } else {
        "no"
    };
    writeln!(
        out,
        "{} {} (produces {}; notes: {notes})",
        description.name,
        description.version,
        description.produces.join(", ")
    )
    .context("cannot write the output")?;
    for recipe in &description.recipes {
        let seeded = if recipe.seeded {
            "seeded"
        } else {
            "not seeded"
        };
        writeln!(out, "{}  {} ({seeded})", recipe.id, recipe.title)
            .context("cannot write the output")?;
        for (name, decl) in &recipe.inputs {
            writeln!(out, "  {name}: {}", serde_json::to_string(decl)?)
                .context("cannot write the output")?;
        }
    }
    Ok(())
}
