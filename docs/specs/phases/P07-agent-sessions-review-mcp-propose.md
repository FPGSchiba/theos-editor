# P07 · Agent sessions, review, MCP propose — phase spec

Status: approved (#84) · 29 Nov 2026 · repo of the build: `theos-editor`
Source: `docs/specs/00-umbrella.md` §3 P07, version 9. Scope and acceptance criteria come from
there; this spec decides how.
Changes: 1 Dec 2026 — errata from the build (#90): §5.2 (session ids never reused; removal at
close; projects in a repository subfolder), §5.4, §5.5 (approvals absorbed, `Behind` clears by
rejection, `script_propose` built after catch-up), §5.6 (the lock's span and wait), §5.8 (what is
an entry), §5.9 step 4 (conflicts of deletes and adds), §5.12 (`list --all` after removal).

## 1. Goal

After P07, Claude proposes changes to the content project over MCP, and Jann reviews them from the
command line:

- **Sessions.** Each `theos-mcp` process that proposes gets an agent session. A session has its
  own git worktree in `.theos/cache/worktrees/<session>` on the branch `agent/<session>`, a block
  of reserved id numbers per prefix, and an entry in the session registry `.theos/sessions/`. The
  human working tree is never written by a session (CE-23).
- **Proposals.** `codex_propose` and `script_propose` run one or more of P06's commands in the
  session's worktree, through the same preview and verdict as the editor's own commands, on an
  agent route. A proposal that passes is one commit on `agent/<session>`. A proposal with blocking
  findings returns them and commits nothing. A proposal that touches a locked record fails with
  the reason (CE-26).
- **Review.** Each proposal is one review entry. `theos review list | show | approve | reject`
  lists them, shows their word diff and findings, applies one proposal to the human's branch as a
  commit with an `Approved-by:` trailer, or rejects it with a note (CE-24, CE-25). `review_list`
  answers the same list over MCP.
- **Control.** `theos session list | pause | resume | close` lets the human pause a session
  (its propose calls then fail with "paused") and close one, before the editor's UI (P13) does it.

## 2. Acceptance criteria (verbatim from the umbrella)

**CE-23 Agent sessions**
- CE-23.1 Two parallel sessions never touch the human working tree or each other.
- CE-23.2 Ids reserved by two sessions never collide.
- CE-23.3 Propose calls of a paused session fail with "paused".
- CE-23.4 Closing a session removes its worktree and keeps its branch until reviewed.

**CE-24 Review core**
- CE-24.1 Approval aborts when the merged result has errors.
- CE-24.2 A change to a canon truth or a `never` truth is high significance.
- CE-24.3 Approval waits and names the record when the human has uncommitted edits to it.
- CE-24.4 Reject keeps the branch and marks the entry.

**CE-25 Review CLI**
- CE-25.1 `theos review list | show | approve | reject --note` approves a proposal end to end.
- CE-25.2 `show` prints the word diff and findings.

**CE-26 MCP propose tools**
- CE-26.1 `codex_propose`, `script_propose`, `review_list` exist; every proposal appears in
  `theos review list`.
- CE-26.2 A proposal touching a locked record fails with the reason.
- CE-26.3 A proposal with blocking findings returns them and commits nothing.

## 3. Scope

In scope:
- the session registry, session worktrees and branches, id blocks, pause and close
  (`theos_studio::session`);
- the agent route on P06's pipeline, proposals as lists of P06 commands, the lock rules for
  agents (`theos_studio::propose`);
- review entries, significance, approval and rejection (`theos_studio::review`);
- `theos review list | show | approve | reject` and `theos session list | pause | resume | close`;
- the MCP tools `session_open`, `codex_propose`, `script_propose` and `review_list`, and an
  optional `from` parameter on `codex_read`;
- `theos new` and every other human id allocation skipping the numbers that sessions reserved,
  with the id picked under the repo lock (§5.4);
- P05's record builder of `theos new` (`create.rs`) refactored into a builder that returns a
  record's path and text from typed values and a body, so `theos new` and the `create` step share
  it (§5.5);
- a beat renderer in `theos-content` next to P02's beat parser (§5.5);
- four small additions to `theos-vcs`: worktrees, applying one commit into a temporary index,
  committing a tree, and a log of a commit range with each commit's files and trailers (§5.1);
- architecture §8: "Approve = merge" becomes "Approve = apply the proposal" (Jann, §4.1); this
  spec PR changes that line.

Not in scope:
- the Review and Changes screens and the session controls in the editor (P13), the status bar's
  agent marker (P11 shows it from the registry this phase writes);
- the other propose tools of architecture §9 (`gen_run`, `gen_pick`, `note_add`, `note_resolve`,
  `atlas_place`, `quest_propose`, `pipeline_run`): their phases add them, each as one module and
  one registration line, on the agent route and the session this phase builds;
- the `Engine` variant of `ReviewPayload` (the engine part; feature `engine` is off);
- comments and agent replies (P19, decision 0002);
- undoing an approval (the human reverts with git, P13 later).

## 4. Decisions

### 4.1 Decided by Jann (29 Nov 2026)

| Question | Choice |
|---|---|
| What is reviewed | **One proposal (one commit) at a time.** Each proposal is approved or rejected on its own. Approval applies only that proposal's change, three-way, onto the human's branch, as a commit with `Approved-by:`. A proposal that builds on one that is not on the human's branch fails to apply and says which. Architecture §8's "Approve = merge" becomes "Approve = apply". Not chosen: a real merge up to the proposal (forces review in order), the whole session as one entry (no partial approval). |
| Who starts and ends a session | **One session per `theos-mcp` process.** It opens on the first propose call (or `session_open`) and closes when the client disconnects. A session whose process died is closed by the next `theos` or `theos-mcp` that opens the registry. Not chosen: sessions the human starts with a brief before Claude can propose. |

### 4.2 Probes (29 Nov 2026, Windows 11, git 2.56.1.windows.1)

- **Applying one proposal on its own.** In a repository with `main` and `agent/s1` (proposal 1
  changes line 2 of `f.md`, proposal 2 changes `g.md`) and a human commit on `main` that changes
  line 1 of `f.md`:
  - `GIT_INDEX_FILE=<tmp> git read-tree HEAD`, then `git diff --binary --full-index P2~1 P2 |
    git apply --3way --cached` applies proposal 2 alone: "Applied patch to 'g.md' cleanly", and
    `git write-tree` gives the tree of `main` plus proposal 2. The real index and the working tree
    are untouched (`git status` clean).
  - The same for proposal 1 exits 1 with "Applied patch to 'f.md' with conflicts" and leaves
    `f.md` at stages 1–3 of the temporary index; `write-tree` fails. git treats adjacent changed
    lines as one conflict.
  - `--3way` together with `--cached` exists since git 2.32, below the minimum 2.38 (P46).
- **Not usable on 2.38:** `git merge-tree --write-tree --merge-base=<parent>` (cherry-pick
  semantics without an index) needs git 2.40; macOS 13's tools ship 2.39 (P06 §11).
- **The content project** ignores `/.theos/cache` and not `.theos/sessions/`; P01 left that to
  P07. A `.gitignore` holding `*` inside `.theos/sessions/` ignores the folder and itself, with no
  change to the content repository.
- **The walk** (P03) skips `.theos` at any depth, so the human workspace never indexes a session
  worktree under `.theos/cache/worktrees/`.

### 4.3 Approaches considered

| Part | Chosen | Not chosen, and why |
|---|---|---|
| Review unit and approval | One proposal, applied three-way into a temporary index (Jann; probe) | A real merge (in order only); the whole branch (no partial approval); `merge-tree --merge-base` (git 2.40) |
| Writing the approval | Validate the temporary index, `git write-tree`, `git commit-tree` with the trailers from `git interpret-trailers`, `git update-ref` with the old value, then check out only the touched paths in the human's tree | `git cherry-pick` in the human's tree (stops on conflicts in the working tree, sweeps in the human's staged changes); P47's `commit` (commits the whole staged snapshot, which may hold the human's unrelated staged work) |
| Session lifetime | One per `theos-mcp` process (Jann) | Sessions started by the human (a setup step per run) |
| Liveness of a session | An OS file lock on `.theos/sessions/<id>.lock` held by the owning process (`File::try_lock`, as P06's repo lock) | A pid and start time (pid reuse, per-OS probing); a heartbeat (timing guesses) |
| Registry | One JSON file per session in `.theos/sessions/`, git-ignored by a `.gitignore` the studio writes | Tracked in git (pause flags and tool logs are machine state, not content); under `.theos/cache` (architecture §8 names `.theos/sessions/`, and "delete the cache" must not lose reservations) |
| Keeping a session current | Before each proposal, merge the human's `HEAD` into `agent/<session>` in the session worktree (a fast-forward when nothing is pending) | Proposals against the session's start (edits to text the human changed since fail to match); rebasing the session branch (rewrites commits that review entries name) |
| Proposal steps | A list of P06 commands, applied in order in the session worktree; any failure resets the worktree to its last commit | One combined plan (P06 judges one command at a time; a rename cannot join a plan); undo through a journal (the agent route keeps none, P06 §5.10) |
| Edits in a proposal | `old`/`new` text pairs, each `old` found exactly once, turned into P06 `Edit` spans | Byte spans (Claude cannot count bytes reliably); whole-file writes only (large proposals for small edits, and the diff loses its focus) |

## 5. Design

### 5.1 Parts, and the tool or crate each one uses

| Part | Crate, module (indicative) | Tool or crate | Custom code, and why |
|---|---|---|---|
| Worktrees | `theos-vcs::worktree` | `git worktree add -b`, `git worktree remove --force`, `git worktree prune` | — |
| Apply one commit | `theos-vcs::apply` | `git read-tree`, `git diff --binary --full-index`, `git apply --3way --cached`, all with `GIT_INDEX_FILE` | Conflicted paths read from `git ls-files -u -z` |
| Commit a tree | `theos-vcs::commit_tree` | `git write-tree`, `git interpret-trailers`, `git commit-tree -F -`, `git update-ref <ref> <new> <old>` | — |
| Range log | `theos-vcs::range` | `git log --first-parent --no-merges -z --name-status -M --format=<id, subject, body, trailers>` over `<base>..<branch>`; `git diff-tree -r -z --name-status -M` for one commit | A reader for the documented `-z` format. P46's `history` follows one path and takes no range |
| Checking out paths | `theos-vcs` (P47's stage module) | `git checkout <commit> --pathspec-from-file=- --pathspec-file-nul`, `git rm --cached` | — |
| Staged check of another index | `theos-studio::staged` | P05's `check_staged` on a `Git` built with `Git::with_env("GIT_INDEX_FILE", …)`: it already reads the index that variable names | — |
| Record builder | `theos-studio::create` (P05's, refactored) | P02's YAML encoder, `KindSpec::order` | P05's private `fill`, `base`, `place` and `choose_id` become one builder that takes typed values (JSON for the agent, one-line YAML for `--set`) and a body, and returns path and text |
| Beat renderer | `theos-content::body::beat` (next to P02's parser) | P02's YAML encoder for the beat attribute lines | P02 parses beats but has no writer; the parser is the round-trip test |
| Registry | `theos-studio::session::registry` | `serde_json`, `tempfile` (`persist`) for whole-file replacement | The schema of §5.3 |
| Liveness | `theos-studio::session::alive` | `std::fs::File::try_lock` | — |
| Id blocks | `theos-studio::session::ids` | P03's index (`ids` by prefix), `git for-each-ref`, `git ls-tree` | The reservation rule (§5.4) |
| Agent route | `theos-studio::propose::route` | P06's `Route`, P47's `stage_records` and `theos_vcs::commit` | §5.6 |
| Proposals | `theos-studio::propose` | P06's commands, `Marks` (P48) | Steps, scope, locks (§5.5–§5.7) |
| Review | `theos-studio::review` | P46's `history`, `diff`; the pieces above | Entries, significance, approval (§5.8–§5.10) |
| CLI | `theos` (`review.rs`, `session.rs`) | `clap` (derive), P05's output helpers | — |
| MCP tools | `theos-mcp::tools::{session_open, codex_propose, script_propose, review_list}` | `rmcp`, `schemars` (P48) | One module per tool |

No new dependency.

### 5.2 Sessions

- **Id.** `s-` and four or more digits, the next after the highest of every registry file, every
  `agent/s-*` branch (`git for-each-ref refs/heads/agent/`) and the session high-water mark
  (`ids.json` key `s`, §5.4 item 4), taken under the repo lock. The mark is raised at every open,
  so a removed session never gives its id back (erratum, build R1 I-4). Branch `agent/<id>`,
  worktree `.theos/cache/worktrees/<id>`.
- **Project in a subfolder.** When the project is a folder below the repository's top
  (`repo::place`, P46), the session's project root is the worktree joined with that place; the
  session's workspace and every path mapping use it (erratum, build R1 I-6).
- **Open** (`Session::open(project_root, git, brief, scope)`), under the repo lock:
  1. close dead sessions (§5.2, "Dead sessions");
  2. pick the id; take the session's liveness lock `.theos/sessions/<id>.lock` and keep it for
     the life of the process;
  3. `git worktree add -b agent/<id> <path> HEAD`; the human's `HEAD` must be a commit on a
     branch (an unborn or detached `HEAD` is `SessionError::NoBranch`);
  4. reserve the id blocks (§5.4);
  5. write the registry file (§5.3), with `base`: the human's `HEAD` at the start;
  6. open a P05 `Workspace` on the worktree. It has its own `.theos/cache` (P03 §6).
- **Close** (`Session::close`): under the repo lock, `git worktree remove --force <path>`, then
  `git worktree prune`; the registry file gets `closed_at`; the liveness lock is released. The
  branch stays (CE-23.4). When the session has no entry, or every entry is approved, the branch
  and the registry file are deleted with it, at close, at a dead session's close and at a close
  from outside of a dead session (one rule, `review::all_approved`; erratum, build R1 I-2); when
  any entry is pending or rejected they stay until the human removes the session
  (`theos session close --remove`, §5.12). The last approval of an already closed session removes
  them too (§5.9).
- **The process's side.** `theos-mcp` opens its session lazily: on `session_open` or the first
  propose call. When stdin closes, it closes the session before it exits. A Windows file open in
  the worktree (the session's own index cache) blocks the removal, so the server drops the
  session's `Workspace` before calling `close`.
- **Dead sessions.** A registry file without `closed_at` whose liveness lock can be taken belongs
  to a process that ended without closing (killed, crashed). `Session::open`, `theos review` and
  `theos session` close such sessions first, as above. A lock file is never deleted while held.
- **Pause** (CE-23.3). `pause` and `resume` set the registry file's `paused`. Every propose call
  reads the file at its start (§5.5 step 1) and fails with `ProposeError::Paused` when set. Read
  tools keep working.
- **Close from outside.** `theos session close <id>` on a live session sets `closing: true`; the
  owning process sees it at its next call, answers that call with "closed by the human", and closes
  the session. On a dead session the command closes it directly.

### 5.3 The registry

`.theos/sessions/<id>.json`, one file per session, replaced whole (write to a temporary file in the
folder, then `persist`). Readers that meet a file mid-replacement retry once. Writers hold the
repo lock. The studio writes `.theos/sessions/.gitignore` with `*` when it creates the folder.

```json
{
  "id": "s-0004",
  "branch": "agent/s-0004",
  "worktree": ".theos/cache/worktrees/s-0004",
  "client": "claude-code 2.1.0",
  "brief": "Draft the clues of floor 4",
  "scope": ["lore/clues", "story/scripts"],
  "base": "c5b99610…",
  "opened_at": "2026-11-29T10:04:11Z",
  "closed_at": null,
  "paused": false,
  "closing": false,
  "ids": { "T": [[300, 399]], "C": [[900, 999]], "S": [[40, 139]] },
  "proposals": 3,
  "rejected": { "s-0004.2": { "note": "contradicts T-012", "by": "Jann", "at": "…", "reverted": true } },
  "log": [ { "tool": "codex_propose", "at": "…", "result": "entry s-0004.3" } ]
}
```

- `client`: the MCP client's name and version from `initialize`.
- `brief` and `scope` come from `session_open` (both optional; empty when the session opened from
  a propose call). A non-empty `scope` limits the folders a proposal may touch (§5.5).
- `log`: one line per propose call: tool, time, and the result (`entry`, `rejected` with the
  number of blocking findings, `refused` with the reason). Arguments are not logged; the commit
  holds what was proposed.
- Approval is not stored here: git records it (§5.8).

### 5.4 Id blocks (CE-23.2)

- **Prefixes:** the kinds whose id rule is a prefix plus a number (data model §3: `T-`, `B-`, `C-`,
  `S-`, `Q-`), read from the kind registry, not a list in P07.
- **Reserving**, under the repo lock, at open and again when a block runs out: for a prefix, the
  block starts one above the highest number of
  1. the ids in the human workspace's index (`HEAD` plus uncommitted files, P03),
  2. every block in every registry file, closed sessions included until they are removed,
  3. the ids on every `agent/*` branch (`git ls-tree -r --name-only` of each branch, ids read from
     the file names, which the data model makes equal to the id),

  4. the high-water mark `.theos/sessions/ids.json`: per prefix, the highest number ever reserved
     (the same file keeps key `s`, the highest session number, §5.2).
     It is only ever raised, so removing a session (and its branch) never frees numbers that its
     rejected proposals used (data model §3: never reused),

  and holds 100 numbers. Holding the repo lock while reading all four makes two reservations
  disjoint (CE-23.2).
- **Using them:** a `create` step of a proposal for a numbered kind takes the next free number of
  the session's block unless it names an id; a named id must lie in the session's block, else the
  step fails with `IdNotReserved`. Numbers are never handed out twice in a session, also after a
  rejected proposal (data model §3: never reused).
- **The human's side:** `theos new` and every caller that asks for the next id (P05's `next_id`)
  skip every number inside a block of a registry file and at or below the high-water mark's
  blocks. The pick moves under the repo lock: P05 chooses the id before `workspace.run` takes the
  lock today, so a session could reserve the number in between. The builder picks it inside the
  command's plan, which runs under the lock (P06 §5.4). Two sessions and the human then never
  pick the same number.
- **Slug ids** (`mother-ilse`) are not reserved. Two sessions that create the same slug both
  propose; the second approval fails on the human's branch with the create's conflict (§5.9).

### 5.5 A proposal

`propose(session, request) -> Result<Proposed, ProposeError>`, in order:

1. **Session state.** Re-read the registry file. `paused` → `Paused`; `closing` → `Closed`.
2. **Bring the session current.** Under the repo lock, in the session worktree:
   1. **Drop rejected work.** Each entry rejected since the last call (registry `rejected`
      without `reverted`) is reverted on `agent/<id>`: `git revert --no-edit <commit>`, with the
      trailer `Reverts: s-0004.2` (no `Proposal:` trailer, so it is no entry, §5.8), and marked
      `reverted` in the registry. The rejected commit stays on the branch (CE-24.4); later
      proposals and `codex_read from: "session"` no longer see its change. A revert that
      conflicts (a later pending proposal builds on the rejected change) is aborted and fails
      with `DependsOnRejected { entry, records }`; the human reviews the later entry, and the
      next call tries again.
   2. **Absorb approvals.** Every approval commit of this session's entries on the human's branch
      since `base` that is not yet an ancestor of `agent/<id>` is absorbed, oldest first: merge
      its parent normally (a conflict is a real `Behind`), then `git merge -s ours` the approval
      commit (its change is the session's own entry). The merge base then moves past approved
      entries, so a later human edit of the same lines merges cleanly (erratum, build ruling R14).
   3. **Merge the human's branch:** `git merge --no-edit --no-autostash --ff <human HEAD>` (with
      P47's write options). A conflict aborts the merge (`git merge --abort`) and fails with
      `Behind { records }`: a pending proposal of this session and the human's branch changed the
      same records. It clears when that entry is rejected (step 2.1 reverts it). Approving it does
      not clear it: the approval applies the same three-way merge and conflicts too (erratum,
      build ruling R13).

   Merge and revert commits on `agent/<id>` are no entries (§5.8). Both are commits, so P05's
   `pre-commit` hook judges them like any commit (§5.6 "Errors"). The worktree's index is synced.
3. **Scope.** Every path the steps name, before and after, lies in a `scope` folder when `scope` is
   set; else `OutOfScope { path }`.
4. **Locks** (CE-26.2): §5.7, on the paths the steps name, before any write.
5. **Steps.** Each step is run as one P06 command with `workspace.run_with(command, &mut
   AgentRoute)` on the session's workspace (§5.6). A step that is `Rejected` stops the proposal:
   its blocking findings and the index of the step are returned (CE-26.3). Any other error stops
   it too.
6. **On a stop:** the worktree is reset to its last commit: `git reset --hard -q` and `git clean
   -fdq` in the session worktree (its own tree, never the human's), and the workspace's index is
   synced. Nothing is committed.
7. **Commit** (§5.6), as one commit for all steps; it is the review entry.
8. **Log** the call in the registry.

`Proposed { entry, commit, findings, significance }`: `findings` are the warnings the steps
introduced and the standing findings of the touched records.

**Steps** (the JSON of `codex_propose`, which maps one to one onto P06 commands):

| Step | Fields | P06 command |
|---|---|---|
| `create` | `kind`, `id` (optional for numbered kinds), `fields` (object), `body` (string) | `Create` with the text built by P05's record builder for `theos new` (the kind's folder and field order) |
| `edit` | `id`, `edits`: `[{ "old", "new" }]` | `Edit`: each `old` must occur exactly once in the record's LF text, else `EditNotFound` or `EditAmbiguous` naming the `old` |
| `set` | `id`, `fields` (object; `null` removes a field) | `Patch` with `PatchOp`s in the kind's order |
| `write` | `id`, `text` | `Write` |
| `delete` | `id` | `Delete` |
| `rename` | `id`, `to` | `Rename` |

Steps name records by id, read in the session's workspace after step 2, so a later step sees what
an earlier step of the same proposal did. The base each command needs is taken from the file as it
is right then in the worktree: the session's worktree has no other writer.

**`script_propose`** is a step of its own (`Step::Script`), built inside `propose` after step 2,
so a paused or closed session answers that first, the script is read as the human's branch now
holds it, and failures are logged; an `id` whose record is not a script is refused (erratum,
build R1 I-5). It builds one step from a structured script: `id` (absent: a new script from the
`S-` block), `title`, `where`, `fields`, and `beats`: `[{ "name", "at", "with", "says", "reveals",
"text" }]`. It renders the body with the beat grammar (`## Beat <n> — <name>` and
the beat attribute lines of data model §9.4, by the beat renderer of §5.1, not a template in P07) and proposes a `create`, or
a `write` of the whole script when it exists. Beats are numbered in the order given.

### 5.6 The agent route

`AgentRoute` implements P06's `Route`:

- **`holds_lock` = false.** The pipeline writes the session's own worktree, which no other
  process writes. The commit takes the repo lock itself (step 7 below), because it touches the
  shared `.git`. The lock is always the project root's (P06 §5.9), not the worktree's.
- **`finish`** collects the applied plan (paths and `moved`) of each step and adds no journal
  entry. It returns `Ok(None)`.

After the last step, the proposal commits (step 7 of §5.5):

1. stage the touched paths in the worktree and judge its staged snapshot, without the repo lock:
   both touch only the session's own worktree, index and cache (erratum, build F0);
2. take the repo lock on the project root (purpose `propose s-0004`); agent operations wait up to
   60 s for it (`AGENT_WAIT`), longer than a human command's 10 s, since an MCP call is not
   interactive (erratum, build F0); take the entry number;
3. `theos_vcs::commit` in the worktree with the message `<summary>` and the trailers
   `Session: s-0004`, `Proposal: s-0004.3` and `Significance: high` (§5.10). Hooks run as for any
   commit; P05's `pre-commit` judges the worktree's staged snapshot again.
4. release the lock; bump `proposals` in the registry.

`summary` is required on every propose call (the commit's subject; the review list shows it). An
empty summary is `ProposeError::Summary` before anything runs.

**Errors: the step verdict and the commit rule.** Each step is judged by P06's verdict, which
blocks only the errors the step introduces. The commit is judged by P05's rule, which blocks any
error in the staged snapshot (P05's hook; P47's `commit`). The two agree whenever the human's
branch has no error, which the hook keeps true for every commit made through git. When the branch
does have an error (a commit made with `--no-verify`, or a rule raised to error since), the hook
refuses the proposal's commit, the merge commit or the revert commit of step 2. That is
`ProposeError::Blocked(StagedCheck)`: the worktree is reset as in step 6, nothing is committed,
and the result names the standing errors and says they are on the human's branch. The proposal
succeeds again once the human fixes them. Approval uses the same rule (§5.9 step 5).

### 5.7 Locked records (CE-26.2)

A proposal is refused before any step runs, with `Locked { id, path, reasons }` naming each
record and its reasons, when a step:
- changes, deletes or renames a record that is locked in the session's workspace: P48's `Marks`
  (`canon`, `never`, `formalism`, `style`); for a renamed record, its inbound links in locked
  records count too, because the rename would rewrite them;
- creates a record under `canon/formalism/` (the mirror);
- sets a style's `state` to `locked` or from `locked` (architecture §9: locking and unlocking are
  never done over MCP).

Proposing `status: canon` or `target: never` on a draft record is allowed. It is a proposal like
any other, and its entry is high significance (§5.10).

The same check runs again on the steps' plans (the paths the commands actually change), so a step
whose plan reaches a record the request did not name, like a rename's inbound links, is caught.

### 5.8 Review entries

- **Entry:** a non-merge commit on `agent/<id>` whose trailer `Proposal:` names this session
  (`<id>.<n>`) and that carries no `Approved-by:`; after a fast-forward catch-up, another session's
  approval commit is on the branch too and is no entry (erratum, build R1 I-3). Its id is
  the trailer's value (`s-0004.3`). The range log of §5.1 (`theos-vcs::range`) over
  `<base>..agent/<id>` lists a session's entries with their files and trailers.
- **Payload:** `ReviewPayload::Content(ContentEntry { id, session, commit, summary, significance,
  records, state })`, `#[non_exhaustive]`; the engine part adds `Engine` (architecture §8).
- **State,** derived each time it is asked:
  - `approved`: the human's branch, since the session's `base`, holds a commit with the trailers
    `Proposal: <entry>` and `Approved-by:` (`git log <base>..HEAD
    --format=%(trailers:key=Proposal,valueonly)`);
  - `rejected`: the entry is in the registry's `rejected`;
  - else `pending`.
- **List:** every session in the registry, open and closed, and their entries, newest first, with
  each entry's records (the range log's files of the commit, named by record with P46's
  `named` helper, as `changes` names status entries) and significance.

### 5.9 Approval (CE-24.1, CE-24.3, CE-25.1)

`approve(entry, git) -> Result<Approved, ApproveError>`, on the human workspace, holding the repo
lock (purpose `approve s-0004.3`) from step 2 to the end:

1. Refuse an entry that is not `pending` (`NotPending { state }`).
2. Take the lock. The human's `HEAD` must be a commit on a branch (`NoBranch`).
3. **Uncommitted edits** (CE-24.3): P46's `status` of the human tree. A path the entry touches that
   has a staged or unstaged change, or an untracked file at a path the entry creates, gives
   `Waiting { records }`, naming each record by id (by path for files that are not records).
   Nothing is changed; the entry stays pending. The caller tries again after the human committed
   or discarded (P13 retries when the record turns clean; the CLI says so, §5.12).
4. **Apply** into a temporary index file in `.theos/cache/` (`GIT_INDEX_FILE`): `read-tree HEAD`,
   then `diff --binary --full-index <commit>~1 <commit> | apply --3way --cached`. Conflicted paths
   give `Conflict { records }`; an empty result (the change is already on the branch) gives
   `AlreadyApplied`. A delete or add that meets a human change (delete/modify, add/add such as two
   sessions creating one slug) makes `apply` fail without unmerged entries; the conflicting paths
   are then the paths both `<commit>~1..<commit>` and `<commit>~1..HEAD` change (`diff-tree`),
   given as `Conflict { records }` too (erratum, build rulings R22, R28).
5. **Validate the merged result** (CE-24.1): P05's `check_staged` on the temporary index. Any error
   gives `Errors(StagedCheck)`: the approval aborts, nothing is written, the entry stays pending.
   "Any error" is P05's commit rule, read literally from CE-24.1: the approval is a commit, and a
   commit through git with an error in its snapshot is refused by the hook too. The view of
   `Errors` separates the errors the proposal introduces (P05's `introduced` against `HEAD`) from
   the standing ones, so the human sees whether the proposal or the branch is at fault.
6. **Commit:** `write-tree` of the temporary index; the message is the entry's message with its
   `Session:` and `Proposal:` trailers kept, plus `Approved-by: <user.name> <<user.email>>` (git's
   identity; none set → git's own error), put in place by `git interpret-trailers`; `commit-tree
   -p HEAD -F -`; `update-ref HEAD <new> <old>` (a `HEAD` that moved since step 2 fails, and
   nothing is written). `commit-tree` signs as the user's `commit.gpgSign` says. No hook runs:
   step 5 is the same check P05's hook makes.
7. **Bring the human tree in line,** for the touched paths only: `git checkout <new>
   --pathspec-from-file=- --pathspec-file-nul` for added and changed paths; for deleted paths
   `git rm --cached -q` and the file's removal. Other staged and unstaged work of the human is
   untouched (step 3 made sure the touched paths had none). The bytes are git's checkout bytes, so
   `core.autocrlf` and filters apply as for any checkout.
8. Sync the human workspace's index on the touched paths; remove the temporary index; release the
   lock.

`Approved { commit, entry, check }`: `check` carries the warnings of step 5.

When every entry of a closed session is approved, the branch and the registry file are deleted
(§5.2).

### 5.10 Significance (CE-24.2)

A level per entry, the highest that any touched record reaches, before or after the change:

| Level | When |
|---|---|
| high | a truth with `status: canon` or `target: never`; any record with `status: canon`; a locked style; anything under `canon/formalism/` |
| medium | a record deleted or renamed; a truth, clue or belief whose reveal fields change (the inputs of P04's ledger) |
| low | everything else |

"Before" is the record on the human's branch, "after" the record in the entry's commit, so a draft
truth that a proposal makes canon or `never` is high. The rules are one function over the touched
records' front matter (P02), with no list of rules elsewhere. The level is stored as the commit's
`Significance:` trailer when proposed (for `git log` readers) and computed again when listed,
because the human's branch may have changed since.

### 5.11 Rejection (CE-24.4)

`reject(entry, note, by)`: refuses an entry that is not pending; under the repo lock, adds
`{ note, by, at }` to the registry's `rejected`. The branch and its commits stay. `by` is git's
`user.name`. A rejected entry is listed as `rejected` with its note. A rejected entry cannot be
approved; the agent may propose again.

### 5.12 The command line

```text
theos review list    [--all] [--project <folder>] [--json]
theos review show    <entry> [--project <folder>] [--json]
theos review approve <entry> [--project <folder>] [--json]
theos review reject  <entry> --note <text> [--project <folder>] [--json]
theos session list   [--project <folder>] [--json]
theos session pause | resume <session> [--project <folder>] [--json]
theos session close  <session> [--remove] [--project <folder>] [--json]
```

- `list` shows pending entries; `--all` adds approved and rejected ones. One line per entry: id,
  significance, state, summary, records.
- `show` prints, for each touched file, P46's diff of the entry's commit (`Side::Commit`, with one
  `Commit` per file built from the range log's files): front
  matter by field and the body word by word, in P46's text form; then the findings of the merged
  result as `approve` would see them (steps 3–5 of §5.9, without writing), one line each in P05's
  finding format (CE-25.2). A conflict or a wait is printed as a note instead of the findings.
- `approve` prints the new commit's id. `reject` requires `--note`.
- `close --remove` also deletes the branch and the registry file of a closed session whose entries
  are all reviewed; a pending entry refuses it.
- A removed session leaves the list, `--all` included; its approvals stay in git log with their
  `Proposal:` and `Approved-by:` trailers (erratum, build ruling R20).
- **Exit codes** (P05 §5.4): 0 done; 2 could not run or refused (`Errors`, `Conflict`,
  `NotPending`, `Locked`, git failing); **3: `approve` waits** (`Waiting`): stderr says "approval
  waits: uncommitted edits to T-012; commit or discard them, then approve again". 1 stays `check`'s.
- `--json`: the views in `theos_studio::views::review` and `views::session`, with P05's rules
  (snake case, every key present).

### 5.13 MCP tools

One module per tool under `theos-mcp/src/tools/`, one line each in the router (P48 §5.2).

| Tool | Parameters | Result | Annotation |
|---|---|---|---|
| `session_open` | `brief` (string), `scope` (list of folders), both optional | the session: id, branch, id blocks, scope | — |
| `codex_propose` | `summary` (required), `steps` (§5.5, at least one) | `Proposed`, or an error result | — |
| `script_propose` | `summary` (required), the script of §5.5 | `Proposed`, or an error result | — |
| `review_list` | `session` (optional: own session `"self"` or an id), `state` (optional) | the entries of §5.8, records with P48's marks | `readOnlyHint: true` |
| `codex_read` (P48) | adds `from`: `"project"` (default) or `"session"` | the record as the session's worktree holds it | `readOnlyHint: true` |

- **One session per process.** The server holds an `Option<Session>` in its `State`. `session_open`
  on a process that has a session returns it unchanged, with a note that brief and scope are set
  once.
- **Error results** (P48 §5.11): `Paused` gives the text "paused: the human paused this session;
  wait for them to resume it"; `Rejected` gives the blocking findings as P05's finding lines and
  "nothing was committed"; `Locked` names each record and reason. Each starts with a word Claude
  can act on: `paused`, `closed`, `rejected`, `locked`, `out of scope`, `behind`, `invalid`.
- **The read-only server becomes a proposing one**, as architecture §9 says. The server
  instructions text adds one paragraph: proposals land in review, the human approves, and locked
  records are refused.
- **Never over MCP** (architecture §9): no tool approves, rejects, pauses, resumes or closes. A
  test lists the router's tools and checks that none of the review or session verbs is there.

### 5.14 Errors and logging

- `SessionError`, `ProposeError`, `ApproveError` (`thiserror`, `#[non_exhaustive]`), each variant
  with what a user needs: the records, the reasons, git's message whole. They wrap P06's
  `CommandError`, P06's `LockError`, P46/P47's `GitError` and `StudioError`.
- `tracing`: `info` for a session opened, closed, paused; a proposal committed or rejected; an
  approval or rejection. `debug` for the git commands' arguments. `warn` for a dead session closed.

### 5.15 Fixtures and tests

- **Fixture:** `crates/theos-studio/tests/fixtures/review/`, a small synthetic project (marked
  synthetic) from the data model's examples: a draft truth, a canon truth, a `never` truth with two
  clues, a script with beats, a formalism mirror file. No style kind is registered before P26
  (`marks.rs`), so the locked-style cases run at library level on a workspace whose registry adds
  a style kind, as P48's marks test does; the rule itself reads `Marks`, so P26 needs no change. Tests copy it into a
  temporary folder, `git init` it and commit it.
- **Real git** for every test, as in P46 and P47.
- **Two processes** for CE-23.1 and CE-23.2: the test binary started again in a helper mode (P06's
  pattern), each process opening a session and proposing.
- **CLI tests** run the built `theos` binary (P05's pattern); **MCP tests** speak to the built
  `theos-mcp` with rmcp's client (P48's pattern).

### 5.16 How each AC is proven

Tests carry `// AC: <id>` directly above a `#[test]` function.

| AC | Proven by |
|---|---|
| CE-23.1 | Two processes each open a session and propose three changes to the same record and to a record of their own. Afterwards: every file of the human working tree has its bytes (hashed before and after), `git status` of the human tree is unchanged, the human index file's hash is unchanged; each session's worktree and branch hold only its own proposals; neither worktree holds a file the other wrote. |
| CE-23.2 | Two processes open sessions at the same moment (a barrier file), each creating ten truths and ten clues without naming ids; the 40 ids are distinct and lie in disjoint blocks. A third session opened after one of them closed reserves above both. `theos new truth` run while both are open picks a number outside both blocks. |
| CE-23.3 | After `theos session pause <id>`, `codex_propose`, `script_propose` and a `create` through the library fail with "paused", nothing is committed, and `review_list` still answers; after `resume`, the same call commits. |
| CE-23.4 | Closing a session (stdin closed on `theos-mcp`, and `theos session close` on a killed process's session) removes the worktree folder and its `git worktree list` entry, and `agent/<id>` still points at the last proposal. After every entry is approved the branch is gone; with one rejected it stays. |
| CE-24.1 | A proposal that is valid alone, but whose merged result has an error because the human's branch changed since (the human committed a clue that the proposal's change to a truth's target turns into a `never-confirm` error), aborts with `Errors`: the human's `HEAD`, index and working tree are unchanged (hashed), and the entry stays pending. |
| CE-24.2 | Agents cannot change a truth that is already canon or `never` (CE-26.2), so the entries are made the two ways such a change reaches review: (a) a proposal edits a draft truth, and the human then makes that truth canon, and in a second case sets its `target` to `never`, on the human's branch: both entries list as high; (b) proposals that set a draft truth's `status: canon` and its `target: never`: high. A proposal that fixes a typo in a draft location is low, one that deletes a draft record medium. Unit tests cover each row of §5.10. |
| CE-24.3 | With an unstaged edit, and separately a staged edit, to a record the entry changes, `approve` returns `Waiting` naming that record's id, writes nothing, and the CLI exits 3 with the record in its message. With an edit to another record, it approves and the other edit is still there, byte for byte, staged or unstaged as it was. |
| CE-24.4 | `reject --note` keeps `agent/<id>` at the same commit, the entry lists as `rejected` with the note, and `approve` of it fails with `NotPending`. |
| CE-25.1 | End to end through the binaries: `theos-mcp` receives a `codex_propose`; `theos review list` shows the entry; `theos review show` exits 0; `theos review approve` exits 0; the human's `HEAD` is a commit with the change, `Approved-by:` and `Proposal:` trailers, and the human working tree holds the new bytes; `list` no longer shows it, and `list --all` shows it approved. `reject --note` on a second entry marks it. |
| CE-25.2 | `theos review show` of an entry that edits a sentence in a body and a field prints the word-level change of the sentence and the field's old and new value, and the merged result's warning as a finding line; `--json` has the same in the view. |
| CE-26.1 | `tools/list` of `theos-mcp` holds `codex_propose`, `script_propose` and `review_list`; a `codex_propose` with three steps and a `script_propose` of a new script with two beats each give an entry that `theos review list` and `review_list` show. The script's body parses with P02's beat grammar and its beats are numbered 1 and 2. |
| CE-26.2 | `codex_propose` steps that edit a canon truth, set a field of a `never` truth, delete a formalism record, and rename a draft record that a canon record links to, and (at library level, with a style kind registered) edit a locked style and lock a draft style, each fail with `Locked` naming the record and reason; nothing is committed and the worktree is clean. |
| CE-26.3 | A proposal whose second step adds a clue that reveals a `never` truth returns the `never-confirm` finding with the step's index; `agent/<id>` did not move, the worktree is clean (`git status` empty), and the next valid proposal commits. |

Untagged tests cover: dead-session cleanup, `Behind`, `DependsOnRejected`, a rejected entry reverted at the next call, `Blocked` on a branch with a standing error, `AlreadyApplied`, `Conflict`, scope,
`IdNotReserved`, `EditNotFound`/`EditAmbiguous`, a `HEAD` moved during approval, the registry's
`.gitignore`, and that no review or session verb is an MCP tool.

Worktree removal with open files, file locks and process kills differ per OS: the build PR gets
the labels `windows` and `macos` (CLAUDE.md, "CI minutes").

## 6. Interfaces

### 6.1 From earlier phases

| Phase | What P07 relies on |
|---|---|
| P05 | `Workspace::open` on a worktree; `check_staged`, which P07 points at a temporary index; the record builder and `next_id` of `theos new`; the CLI's project resolution, output and exit codes; the views' rules |
| P06 | `Route`, `Applied`, `run_with`; the commands; `Rejected`; `lock::acquire` on the project root |
| P46 | `Git`, `history`, `status`, `changes`, `diff` with `Side::Commit`, minimum git 2.38 |
| P47 | `Git::output`, the write options, `stage_records`, `theos_vcs::commit` with `Trailer`, `IndexLocked` |
| P48 | The server, `State`, the one-module-per-tool router, `Marks` and `LockReason`, error results |

### 6.2 For other phases

| Phase | Uses |
|---|---|
| P09, P21, P22, P27 | `AgentRoute` and `propose` for `gen_pick`, `quest_propose`, `atlas_place`, `pipeline_run`; their steps are P06 commands or new commands on the same route; the session's id blocks |
| P11 | The registry for the status bar's agent marker ("claude · mcp · propose only") |
| P13 | `review::list`, `show`'s data (diff and the merged result's findings), `approve` with `Waiting` (retried when the record turns clean), `reject`; `session::pause`, `resume`, `close`; significance for sorting |
| P19 | Agent replies are comments, not proposals (decision 0002); comment files are not records, so the agent route can write them with P06 commands if P19 decides so |

## 7. Risks

- **Windows file locks on worktree removal.** The session's index cache is a SQLite file in the
  worktree; an open handle blocks `git worktree remove`. Mitigation: drop the workspace first
  (§5.2); a failed removal leaves the session `closing`, and the next cleanup tries again.
- **A proposal that depends on an earlier one.** Applying it alone conflicts or fails to validate.
  The error names the records, and the review list shows the earlier entry; P13 can offer
  "approve together" later.
- **The human's branch switched.** Entries are judged against the current branch; an entry
  approved on another branch shows as pending. Accepted: the review is of the branch the human is
  on.
- **Stale merges into the session.** A session that stays open long merges the human's `HEAD`
  before each proposal; a conflict blocks it with `Behind` until the earlier entry is reviewed.
- **Approvals skip hooks.** `commit-tree` runs no hook. The validation is the hook's own check;
  a user hook beyond P05's does not run for approvals. Signing is honoured.

## 8. Review Focus — inputs most likely to break it

- Two sessions opening at the same instant (id and block races); a crash between `worktree add`
  and the registry write; a crash between `commit-tree` and the checkout of the paths.
- Paths with spaces, non-ASCII names, case-only renames, CRLF records under `core.autocrlf=true`
  through apply and checkout.
- A proposal that renames a record another pending proposal edits; a proposal that creates a slug
  the human created meanwhile.
- A human `HEAD` that moves between status and `update-ref`; a detached or unborn `HEAD`.
- The pause flag set between step 1 and the commit of a proposal (the commit still happens: the
  check is at the start; accepted, ruling below).
- A registry file that is half-written, missing, or from an older format.
- `edit` steps whose `old` occurs twice, contains CRLF, or spans a front-matter boundary.

## 9. Rulings (Claude's calls)

- Ruling: approval writes with `commit-tree` and `update-ref`, not `git commit` — the human's
  unrelated staged work must not enter the approval commit, and the three-way apply already lives
  in a temporary index — cost if wrong: a user hook other than P05's does not run on approvals.
- Ruling: "waits" (CE-24.3) is a result, `Waiting { records }`, with exit code 3, not a blocking
  wait in the process — a CLI that blocks until the human saves elsewhere is a hang; P13 retries
  when the record turns clean — cost if wrong: a watcher loop in the CLI.
- Ruling: the session merges the human's `HEAD` before each proposal — Claude reads the human's
  tree, so its edits match text the session's worktree must also hold — cost if wrong: merge
  commits on agent branches, which the entry list skips.
- Ruling: the registry lives in `.theos/sessions/` with its own `.gitignore` (`*`) — architecture
  §8 names the folder, and no change to the content repo is needed — cost if wrong: one line in
  the content repo's `.gitignore` later.
- Ruling: liveness is an OS file lock per session — the OS releases it on any exit, as P06's repo
  lock — cost if wrong: a pid check.
- Ruling: blocks of 100 numbers per prefix, a new block when one runs out — enough for a session,
  small enough that numbers stay dense — cost if wrong: one constant.
- Ruling: slug ids are not reserved — only numbered ids have a "next"; a slug clash shows as a
  conflict at approval — cost if wrong: a reservation list for slugs.
- Ruling: the session's `scope` is set by the agent through `session_open` and enforced — it
  documents and limits a session's intent, and the human sees it in `session list` — cost if
  wrong: a parameter nobody uses.
- Ruling: significance levels as in §5.10 (medium for deletes, renames and reveal changes) —
  CE-24.2 fixes high; medium marks what changes the ledger or the link graph — cost if wrong: one
  function.
- Ruling: `codex_read` gains `from: "session"` — after its first proposal Claude must read what its
  own session holds, which the human's tree does not — cost if wrong: one parameter.
- Ruling: the pause check is at the start of a propose call; a call already running finishes —
  stopping a commit half-way leaves the worktree to clean, and calls are short — cost if wrong: a
  second check before the commit.
- Ruling: proposal steps run as separate P06 commands, and a stop resets the worktree with `git
  reset --hard` and `git clean` — the worktree is the session's own, and P06 judges one command at
  a time — cost if wrong: an intermediate state that one step's verdict judged without the next.
- Ruling: approval is not stored in the registry; git's trailers are the record — "git is the
  history" — cost if wrong: a `git log` per list, bounded by the session's `base`.
- Ruling: a rejected entry is reverted on the session branch at the session's next propose call,
  with a `Reverts:` commit — the rejected commit stays on the branch (CE-24.4), and later proposals
  must not build on rejected content or stay `Behind` for good — cost if wrong: revert commits on
  agent branches, which the entry list skips.
- Ruling: proposal commits and approvals block on any error in the snapshot (P05's commit rule),
  steps only on introduced errors (P06's verdict) — CE-24.1 says "has errors", and an approval is
  a commit, which the hook refuses on any error; the hook keeps the branch error-free, so the two
  rules agree in practice — cost if wrong: approvals blocked by a standing error on the branch
  until the human fixes it.
- Ruling: P05's `create.rs` becomes one record builder for `theos new` and the `create` step,
  and the next id is picked under the repo lock — two builders would drift, and a pick outside
  the lock races a session's reservation — cost if wrong: a refactor of P05 code that its tests
  must keep green.
- Ruling: a high-water mark `.theos/sessions/ids.json` outlives removed sessions — removing a
  session's branch would otherwise free numbers its rejected proposals used — cost if wrong: one
  small file.
- Ruling: the locked-style rule is tested at library level with a style kind registered — no
  style kind exists before P26 — cost if wrong: P26 adds the end-to-end case.
- Ruling: the approval trailer is `Approved-by: <user.name> <<user.email>>` — git's identity is
  the one person approving — cost if wrong: the trailer's format.

## 10. Left to the builder

- Module and type names, as long as §5 and §6 hold.
- The texts of tool descriptions, error results and CLI messages, within §5.12–§5.13.
- The JSON field names of the review and session views, within P05's rules.
- How the two-process tests synchronise (a barrier file or a pipe).
- Whether the temporary index lives under `.theos/cache/` or git's own folder, as long as it never
  replaces the human's index.
