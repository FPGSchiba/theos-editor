//! `gen_pick` (P09 §5.8, §5.10): a done seed proposed as a new version of the run's parent. The
//! outputs are copied into the binaries folder when the pick is made (J2), the version is one
//! `create` with the id picked in the session's worktree after the catch-up (plan ruling P3),
//! and the pick is appended to the seed's `kept.json` after the commit.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::Deserialize;
use theos_vcs::Git;

use crate::generate::GenError;
use crate::generate::keep::{append_kept, plan_in, step_fields, version_fields};
use crate::generate::run::{Kept, read_run};
use crate::lock::{AGENT_WAIT, acquire};
use crate::propose::run::{Proposed, propose_built};
use crate::propose::{ProposeError, Step};
use crate::session::Session;
use crate::user_settings;

/// A pick as an agent sends it.
#[derive(Deserialize, JsonSchema, Clone, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PickRequest {
    /// The run id (`r-…`), of any owner.
    pub run: String,
    /// The done seed to keep.
    pub seed: u64,
    /// The notes of the parent the version addresses (`n1`, …).
    #[serde(default)]
    pub addresses: Vec<String>,
    /// The commit's subject; the review list shows it.
    pub summary: String,
}

/// Proposes seed `request.seed` of the run `request.run` as the next version of the run's
/// parent, as [`propose`](crate::propose::propose) does, with the tool name `gen_pick`; then
/// appends `{version, by: <session>, entry}` to the seed's `kept.json` under the repo lock. A
/// `kept.json` that cannot be written leaves the entry standing, with a warning in the log.
///
/// # Errors
///
/// As [`propose`](crate::propose::propose); [`ProposeError::Generate`] when no binaries folder
/// is set, the run cannot be read, the seed is not done, an address is no note of the parent or
/// the outputs cannot be copied.
pub fn pick_propose(
    session: &mut Session,
    git: &Git,
    request: &PickRequest,
) -> Result<Proposed, ProposeError> {
    let root = session.project_root().to_path_buf();
    let picked: RefCell<Option<(PathBuf, String)>> = RefCell::new(None);
    let proposed = propose_built(session, git, "gen_pick", &request.summary, &|session| {
        let (run_dir, version, step) = pick_step(session, &root, request)?;
        *picked.borrow_mut() = Some((run_dir, version));
        Ok(vec![step])
    })?;
    if let Some((run_dir, version)) = picked.into_inner() {
        let kept = Kept {
            version,
            by: session.id().to_owned(),
            entry: Some(proposed.entry.clone()),
            review: None,
        };
        record_pick(&root, &run_dir, request.seed, &kept);
    }
    Ok(proposed)
}

/// The `create` of the version, after the outputs are copied; with the run folder and the
/// version id.
fn pick_step(
    session: &mut Session,
    root: &Path,
    request: &PickRequest,
) -> Result<(PathBuf, String, Step), ProposeError> {
    let binaries = user_settings::binaries_root()?.ok_or_else(|| {
        GenError::Refused(
            "no binaries folder is set; the human sets `binaries_root` in the user settings"
                .to_owned(),
        )
    })?;
    let run = read_run(root, &request.run)?;
    let workspace = session.workspace()?;
    let planned = plan_in(
        workspace,
        root,
        &binaries,
        &run,
        request.seed,
        &request.addresses,
    )?;
    let fields = version_fields(
        &planned.parent_kind,
        &planned.parent,
        &planned.manifest,
        run.from.as_deref(),
        planned.outputs,
        &request.addresses,
    );
    let step = Step::Create {
        kind: format!("{}-version", planned.parent_kind),
        id: Some(planned.version.clone()),
        fields: step_fields(fields),
        body: None,
    };
    Ok((planned.run_dir, planned.version, step))
}

/// Appends the pick to `kept.json` under the project root's repo lock; a failure is logged, the
/// committed entry stands.
fn record_pick(root: &Path, run_dir: &Path, seed: u64, kept: &Kept) {
    let appended = acquire(root, &format!("gen_pick {}", kept.by), AGENT_WAIT)
        .map_err(|error| error.to_string())
        .and_then(|_held| append_kept(run_dir, seed, kept).map_err(|error| error.to_string()));
    if let Err(error) = appended {
        tracing::warn!(
            version = %kept.version,
            entry = ?kept.entry,
            %error,
            "the pick is proposed, but kept.json was not updated"
        );
    }
}
