//! `theos review`: the queue of agent proposals, its diffs, approval and rejection (spec §5.12).

use std::io::Write;
use std::path::Path;

use anyhow::Context;
use clap::Subcommand;
use theos_content::Severity;
use theos_studio::review::{self, ContentEntry, EntryState, ReviewError, ReviewPayload};
use theos_studio::views::review::{ApprovedView, RejectedView, ReviewListView, ShowView};
use theos_studio::{Marks, Workspace};
use theos_vcs::Git;

use crate::{Exit, diff_text, output};

/// What `theos review` does.
#[derive(Subcommand)]
pub(crate) enum Action {
    /// List the pending entries; `--all` adds approved and rejected ones.
    List {
        /// Also list approved and rejected entries.
        #[arg(long)]
        all: bool,
    },
    /// Print the diff of an entry and the findings of its merged result.
    Show {
        /// The entry id, such as `s-0004.3`.
        entry: String,
    },
    /// Approve an entry onto the current branch; exit 3 when uncommitted edits make it wait.
    Approve {
        /// The entry id.
        entry: String,
    },
    /// Reject an entry; its branch stays.
    Reject {
        /// The entry id.
        entry: String,
        /// Why the entry is rejected.
        #[arg(long)]
        note: String,
    },
}

/// Runs `action` on the project and prints its result.
///
/// # Errors
///
/// Fails when there is no project, or the studio refuses; `out` cannot be written.
pub(crate) fn run(
    action: Action,
    project: Option<&Path>,
    json: bool,
    out: &mut impl Write,
    err: &mut impl Write,
) -> anyhow::Result<Exit> {
    let mut workspace = output::workspace(project)?;
    let git = Git::find()?;
    let exit = match action {
        Action::List { all } => list(&workspace, &git, all, json, out)?,
        Action::Show { entry } => show(&mut workspace, &git, &entry, json, out, err)?,
        Action::Approve { entry } => approve(&mut workspace, &git, &entry, json, out, err)?,
        Action::Reject { entry, note } => reject(&workspace, &git, &entry, &note, json, out)?,
    };
    output::in_memory_note(err, workspace.is_in_memory()).context("cannot write the output")?;
    Ok(exit)
}

/// The entries of `payloads`.
pub(crate) fn contents(payloads: &[ReviewPayload]) -> impl Iterator<Item = &ContentEntry> {
    payloads.iter().filter_map(|payload| match payload {
        ReviewPayload::Content(entry) => Some(entry),
        _ => None,
    })
}

fn list(
    workspace: &Workspace,
    git: &Git,
    all: bool,
    json: bool,
    out: &mut impl Write,
) -> anyhow::Result<Exit> {
    let mut payloads = review::list(workspace, git)?;
    if !all {
        payloads.retain(|payload| {
            contents(std::slice::from_ref(payload)).any(|entry| entry.state == EntryState::Pending)
        });
    }
    if json {
        let marks = Marks::load(workspace.index())?;
        output::json(out, &ReviewListView::new(&payloads, &marks))?;
    } else {
        let rows: Vec<Vec<String>> = contents(&payloads).map(entry_row).collect();
        write!(out, "{}", output::columns(&rows)).context("cannot write the output")?;
    }
    Ok(Exit::Ok)
}

/// `<id> <significance> <state> <summary> <records>` as cells.
fn entry_row(entry: &ContentEntry) -> Vec<String> {
    let records: Vec<&str> = entry
        .records
        .iter()
        .map(|record| record.id.as_deref().unwrap_or(&record.path))
        .collect();
    vec![
        entry.id.clone(),
        entry.significance.word().to_owned(),
        entry.state.word().to_owned(),
        entry.summary.clone(),
        records.join(", "),
    ]
}

fn show(
    workspace: &mut Workspace,
    git: &Git,
    entry: &str,
    json: bool,
    out: &mut impl Write,
    err: &mut impl Write,
) -> anyhow::Result<Exit> {
    let shown = review::show(workspace, git, entry)?;
    if json {
        let marks = Marks::load(workspace.index())?;
        output::json(out, &ShowView::new(&shown, &marks))?;
    } else {
        diff_text::write_shown(out, err, &shown).context("cannot write the output")?;
    }
    Ok(Exit::Ok)
}

fn approve(
    workspace: &mut Workspace,
    git: &Git,
    entry: &str,
    json: bool,
    out: &mut impl Write,
    err: &mut impl Write,
) -> anyhow::Result<Exit> {
    match review::approve(workspace, git, entry) {
        Ok(approved) => {
            if json {
                output::json(out, &ApprovedView::from(&approved))?;
            } else {
                for warning in approved
                    .check
                    .findings
                    .iter()
                    .filter(|finding| finding.severity == Severity::Warning)
                {
                    writeln!(err, "{warning}").context("cannot write the output")?;
                }
                writeln!(out, "{}", approved.commit.0).context("cannot write the output")?;
            }
            Ok(Exit::Ok)
        }
        Err(error @ ReviewError::Waiting { .. }) => {
            writeln!(err, "{error}").context("cannot write the output")?;
            Ok(Exit::Waiting)
        }
        Err(ReviewError::Errors(view)) => {
            if !json {
                output::findings(out, &view.check.findings).context("cannot write the output")?;
            }
            Err(ReviewError::Errors(view).into())
        }
        Err(error) => Err(error.into()),
    }
}

fn reject(
    workspace: &Workspace,
    git: &Git,
    entry: &str,
    note: &str,
    json: bool,
    out: &mut impl Write,
) -> anyhow::Result<Exit> {
    review::reject(workspace, git, entry, note)?;
    if json {
        output::json(out, &RejectedView::new(entry, note))?;
    } else {
        writeln!(out, "rejected {entry}").context("cannot write the output")?;
    }
    Ok(Exit::Ok)
}
