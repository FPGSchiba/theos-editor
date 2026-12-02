//! Setup of the review and session tests: a repository made from the synthetic `review` fixture
//! with a session whose proposals the tests then read through the built binary.

use std::path::PathBuf;

use serde_json::{Value, json};
use theos_studio::propose::{ProposalRequest, Proposed, Step, propose};
use theos_studio::session::Session;
use theos_vcs::Git;

use crate::common::{Error, Sandbox, fixture};

/// The shrine's text in the fixture and its replacement in the proposal.
pub const SHRINE_OLD: &str = "Synthetic text of the shrine.";
pub const SHRINE_NEW: &str = "Synthetic altar line.";

/// A committed repository with an open session.
pub struct Agent {
    /// The project and repository top.
    pub top: PathBuf,
    /// The runner the studio proposes with.
    pub git: Git,
    /// The open session; the test closes it or lets it drop.
    pub session: Session,
}

impl Agent {
    /// Copies the `review` fixture (synthetic), commits it with an identity configured, and
    /// opens a session.
    pub fn open(sandbox: &Sandbox) -> Result<Agent, Error> {
        let top = sandbox.copy_project(&fixture("theos-studio/tests/fixtures/review"), "repo")?;
        // The fixture ships a built index cache; the repository ignores the cache folder.
        let cache = top.join(".theos");
        if cache.exists() {
            std::fs::remove_dir_all(&cache)?;
        }
        std::fs::write(top.join(".gitignore"), "/.theos/cache\n")?;
        std::fs::write(
            sandbox.gitconfig(),
            "[user]\n\tname = Synthetic\n\temail = synthetic@example.invalid\n",
        )?;
        sandbox.commit_all(&top)?;
        let config = sandbox.gitconfig();
        let config = config.to_str().ok_or("config path is not UTF-8")?;
        let git =
            Git::find()?.with_env(&[("GIT_CONFIG_GLOBAL", config), ("GIT_CONFIG_NOSYSTEM", "1")]);
        let session = Session::open(&top, &git, "synthetic-client 1.0", "Synthetic brief", &[])?;
        Ok(Agent { top, git, session })
    }

    /// Proposes `summary` with the steps of the JSON array `steps`.
    pub fn propose(&mut self, summary: &str, steps: Value) -> Result<Proposed, Error> {
        let request = ProposalRequest {
            summary: summary.to_owned(),
            steps: serde_json::from_value::<Vec<Step>>(steps)?,
        };
        Ok(propose(
            &mut self.session,
            &self.git,
            "codex_propose",
            &request,
        )?)
    }

    /// Proposes a new title of `T-001` (entry `s-0001.1`).
    pub fn retitle(&mut self) -> Result<Proposed, Error> {
        self.propose(
            "Synthetic retitle",
            json!([{ "op": "set", "id": "T-001", "fields": { "title": "Synthetic retitled" } }]),
        )
    }

    /// Proposes a new title for `T-001` and a new sentence in the shrine.
    pub fn retitle_and_edit(&mut self) -> Result<Proposed, Error> {
        self.propose(
            "Synthetic retitle and edit",
            json!([
                { "op": "set", "id": "T-001", "fields": { "title": "Synthetic retitled" } },
                { "op": "edit", "id": "fates-shrine",
                  "edits": [{ "old": SHRINE_OLD, "new": SHRINE_NEW }] }
            ]),
        )
    }
}
