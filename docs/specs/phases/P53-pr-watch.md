# P53 · PR watch — phase spec

Status: approved (#96) · built in #106 · as built (this erratum, 1 Dec 2026) · repo of the build:
`theos-editor`
Source: `docs/specs/00-umbrella.md` §3 P53, added by umbrella version 12 together with this spec.
Scope and acceptance criteria come from there; this spec decides how.

## 1. Goal

A session that opens or pushes to a pull request finds out, without polling, when that pull
request needs it: a check is red (required or not), the branch fell behind `main`, it conflicts
with `main`, or it is green and done. The working rules stop saving runner minutes, which are free
since the repository became public, and instead say which command to use for what.

After P53:
- `cargo xtask pr-watch [<pr>]` prints the state of a pull request once, then one line each time
  the state changes, and ends when the pull request is merged or closed;
- `CLAUDE.md`, `CONTRIBUTING.md` and the theos-phase skill make every session run it under Claude
  Code's Monitor after opening or pushing to a pull request, and report a pull request as finished
  only on green or merged.

P54 builds on this: `platforms` runs on every pull request that touches code, not required, and
the watch is what makes a red OS check visible.

## 2. Acceptance criteria (verbatim from the umbrella)

**CE-08W PR watch**
- CE-08W.1 `cargo xtask pr-watch [<pr>]` (without a number, the pull request of the current
  branch) prints the state of the pull request once when it starts and then one line each time
  the state changes: the checks of the head commit (every check run and commit status, required
  or not) together with its mergeability; it ends when the pull request is merged or closed.
- CE-08W.2 Every line names the state and the next action: a failed check (with its link and the
  failing gate verdicts or tests and their first message lines), behind `main`, a conflict with
  `main` (with the conflicting files), waiting for Jann (`approval` red on a pull request labelled
  `needs-jann` and not `approved`, which is not a failure), green, merged or closed. A
  mergeability that GitHub has not computed yet and a check that has not started are pending,
  never a verdict.
- CE-08W.3 A new head commit starts the checks afresh; a call to GitHub that fails is retried, and
  only a failure that persists is printed, without ending the watch.
- CE-08W.4 `CLAUDE.md`, `CONTRIBUTING.md` and the theos-phase skill say that runner minutes are
  free, drop the rules that only saved minutes, and say: after opening or pushing to a pull
  request a session watches it with `cargo xtask pr-watch` under Monitor until it is merged or
  closed; it reports a pull request as finished only when the watch says green, waiting for Jann
  or merged; it
  merges `origin/main` into the branch when the watch says behind or conflict; with a table of
  which command to use for what. `docs/gate.md` no longer gives runner prices as a reason.

## 3. Scope

In scope:
- the xtask subcommand `pr-watch`: the `PullRequests` trait in `xtask/src/github/` gains the reads
  it needs, the `gh` implementation and the fake gain them, and a new module `xtask/src/watch/`
  holds the rest;
- the rules in `CLAUDE.md`, `CONTRIBUTING.md` §1 and `.claude/skills/theos-phase/SKILL.md`;
- the cost wording in `docs/gate.md` §1 (the prices of the Windows and macOS minutes). What
  `platforms` does stays the same until P54.

Out of scope:
- any change to a workflow, a required check or a verdict;
- watching several pull requests at once (one watch per session and pull request);
- merging, labelling or commenting: the watch only reads;
- a Claude Code hook that blocks the end of a session (decided by Jann: a rule is enough).

## 4. Decisions

### 4.1 Decided by Jann (1 Dec 2026)

- A non-required check is useful only when someone sees it, and sessions have no good way to
  watch CI. So: a small Rust tool, plus a rule that every session uses it.
- One command watches both the CI and the mergeability, because other sessions merge first and
  change whether a pull request can merge.
- The rule is enough; no hook.
- The rules that saved runner minutes go, now that the repository is public.

### 4.2 What GitHub reports (probed 1 Dec 2026 on #94, `gh` 2.102.0)

- `gh pr view <n> --json state,mergeable,mergeStateStatus,headRefOid,labels`: `mergeable` is
  `MERGEABLE`, `CONFLICTING` or `UNKNOWN`. `UNKNOWN` means GitHub has not computed it yet (seen on
  #94 right after it was opened). `mergeStateStatus` is one of `BEHIND`, `BLOCKED`, `CLEAN`,
  `DIRTY`, `DRAFT`, `HAS_HOOKS`, `UNKNOWN` or `UNSTABLE`.
- `gh pr checks <n> --json name,bucket,state,workflow,link`: every check run and commit status of
  the head commit, including the `platforms result / <os>` statuses. Each has a `bucket` of
  `pass`, `fail`, `pending`, `skipping` or `cancel`.
- On a pull request that waits for Jann, `approval` is in the bucket `fail` by design
  (`docs/gate.md` §5: "CI adds the label `needs-jann` to such a PR and `approval` fails").
- `gh pr checks --watch` exists, but it is not enough: right after a push it can find no checks
  and stop, it redraws its table every 10 s, it does not say why a check failed, and it does not
  look at mergeability.
- `git merge-tree --write-tree --name-only origin/main HEAD` (git 2.38+, probed on 2.56.1) lists
  the files that conflict, without touching the work tree.

### 4.3 Approaches considered

| | What | Verdict |
|---|---|---|
| **1** | An xtask subcommand over the existing `PullRequests` trait and its `gh` implementation; a pure function turns two snapshots into events | **Chosen.** It reuses the GitHub layer and its fake, so the loop can be tested without a network, and it runs alike on Windows and Linux |
| 2 | A shell script around `gh pr checks --watch` | Rejected: bash only, cannot be tested, and still blind to mergeability |
| 3 | A GitHub client crate (`octocrab`) | Rejected: a new HTTP dependency with its own login, when `gh` is already logged in and in use |
| 4 | A Claude Code hook that blocks the end of a session while the pull request is not green | Rejected by Jann (§4.1); it could also trap a session waiting for a slow run |

## 5. Design

### 5.1 Parts, and the tool or crate each one uses

| Part | Tool / crate |
|---|---|
| Reading the pull request and its checks | `gh pr view --json …` and `gh pr checks --json …` through `github::gh_cli::GhCli`, read with `serde_json` |
| Why a check failed | `gh api --allow-escape-sequences repos/<repo>/actions/jobs/<id>/logs` (as built: `gh run view --job <id> --log-failed` refuses until the whole run has ended), then a line filter (§5.4); colour and control characters removed with `anstream::adapter::strip_str` |
| Conflicting files | `git fetch origin main` and the pull request's head (`refs/pull/<n>/head`), then `git merge-tree --write-tree --name-only --no-messages -z origin/main <head>`, through the existing `git` module |
| The branch's pull request | `gh pr view --json number` on the current branch |
| Command line | `clap`, one new variant of `Command` |
| Waiting between polls | `std::thread::sleep`, injected as a trait so tests run without waiting |

Custom code is needed only to merge the two reads into one state, compare states, and word the
lines. No tool does that.

### 5.2 Modules

- `xtask/src/github/mod.rs`: `PullRequests` gains `pr_state(pr) -> PrState` (state, mergeable,
  merge state, head commit, labels), `checks(pr) -> Vec<CheckState>` (name, workflow, bucket,
  link), `branch_pr(branch) -> Option<u64>` and `failed_log(job_link) -> String`. `GhCli`
  implements them; `fake::FakeGitHub` returns a script of snapshots.
- `xtask/src/watch/snapshot.rs`: `Snapshot` is one poll: the `PrState` and the checks.
- `xtask/src/watch/state.rs`: `State`, the classification of a snapshot (§5.3). A pure function.
- `xtask/src/watch/events.rs`: `events(previous: Option<&State>, current: &State) -> Vec<Event>`.
  A pure function, the heart of the tests.
- `xtask/src/watch/digest.rs`: the line filter of a failed job's log (§5.4). A pure function.
- `xtask/src/watch/mod.rs`: the loop. It polls, classifies, diffs, prints, sleeps, retries, and
  stops on merged or closed.

### 5.3 States and lines (CE-08W.1, CE-08W.2)

The state of a snapshot is the first of these that applies:

| State | When | Line, next action |
|---|---|---|
| `MERGED` | `state` is `MERGED` | `MERGED · stop watching; clean up the worktree`. Exits 0 |
| `CLOSED` | `state` is `CLOSED` | `CLOSED · stop watching`. Exits 0 |
| `CONFLICT` | `mergeable` is `CONFLICTING` | `CONFLICT with main in <files> · git merge origin/main, resolve, push` |
| `FAIL` | any check in `fail` or `cancel`, except `approval` while waiting for Jann | `FAIL <check> · <link>`, then up to 10 indented digest lines (§5.4) · `fix, check locally, push` |
| `WAITING FOR JANN` | `mergeStateStatus` is `BLOCKED` or `BEHIND`, every other check passed, `approval` failed, the labels have `needs-jann` but not `approved`, and the set of checks did not change since the previous poll | `WAITING FOR JANN · nothing to do until he approves`; when the branch is behind `main`, a second line `also: behind main · Jann updates the branch when he approves` (information, not an action) |
| `BEHIND` | `mergeStateStatus` is `BEHIND` (a pull request that does not wait for Jann) | `BEHIND main · git merge origin/main, push` |
| `PENDING` | any check `pending`, or `mergeable` `UNKNOWN`, or no checks yet | `PENDING · <done>/<all> checks` (printed on start and when either count changes); a draft adds `· draft: mark it ready for review`, because a draft never turns `GREEN` |
| `GREEN` | every check `pass` or `skipping`, `mergeStateStatus` is `CLEAN`, `UNSTABLE` or `HAS_HOOKS`, and the set of checks did not change since the previous poll | `GREEN · all <n> checks passed · waiting for merge` |

Workflows register their checks one by one: a first poll after a push can list `pr` and
`approval` without any job of `ci` (seen on #95). So `GREEN` and `WAITING FOR JANN` need
GitHub's own word that no required check is missing (`mergeStateStatus`; `BLOCKED` while a
required check is absent or pending) and one more poll with the same set of checks, for checks
that are not required, such as `platforms`. Anything short of that is `PENDING`.

Rules for the lines:
- **Shape.** Every line starts with `pr #<n> · `, so several watches in one session stay apart.
- **What gets printed.** A line is printed when the state changes. A `FAIL` line is also printed
  when a new check fails while the state is already `FAIL`. A state with several facts, such as
  `FAIL` and `BEHIND` together, prints the stronger first and the other as a second line:
  `also: BEHIND main`.
- **New head commit (CE-08W.3).** The checks start afresh: earlier failures are forgotten and a
  `PENDING · new head <sha> · …` line is printed. As built: when the first state on the new head
  is not pending (a `CONFLICT` that a push did not fix), the line `new head <sha>` comes first,
  then the lines of that state; a `CONFLICT` on a new head reads the conflicting files again.
- **One clean line (as built).** Every printed line passes one cleaning step before it is
  written: control characters become spaces, so text from GitHub or git (a check name, a link, a
  file name, a status description) can never add a line or an escape sequence. Errors of `git`
  print only the step and its status, never its stderr.
- **`approval` cancelled (as built).** A cancelled `approval` on a pull request that waits for
  Jann is `PENDING`: only a failed `approval` means waiting.
- **Waiting for Jann (decided by Jann, 1 Dec 2026).** A pull request that waits for Jann is
  kept free of conflicts by its session, and Jann keeps it up to date: when he approves a branch
  that is behind, he clicks GitHub's "Update branch", which pushes from his account, so CI runs
  and auto-merge finishes. So `CONFLICT` ranks above `WAITING FOR JANN` and is always an action,
  while behind `main` on a waiting pull request is a note. The watch goes on until the pull
  request is merged or closed, because a conflict can appear days after the wait began.
- **Exit codes.** `MERGED` and `CLOSED` exit 0. A pull request that cannot be found, or a `gh`
  that is not logged in, exits 1 at once with the reason. Any other GitHub error is retried
  (§5.5). As built: the reason is a line on stdout (`pr #<n> · cannot watch: …`, or
  `no pull request for branch <name>`), because Monitor reads only stdout; an `--interval` below
  10 is a usage error of `clap` (exit 2).

### 5.4 Why a check failed: the digest

For a failed check whose link is a GitHub Actions job, the watch reads the job's log once per
job (as built: through the jobs API, which has the log as soon as the job ends; a read that fails
is tried again the next time the check is printed) and keeps only:
- the gate's `FAIL  <check>` rows (the log has the plain rows; the table goes to the summary);
- nextest's `FAIL [` lines and their `panicked at` line plus the line after it;
- `error[` and `error:` lines from cargo;
- `##[error]` lines.

The first 10 such lines, cut to 200 characters each, go under the `FAIL` line. A log that cannot
be read gives `(log not available: <reason>)`. A check that is not an Actions job, such as a
commit status, shows its description.

### 5.5 Polling and retries (CE-08W.3)

- **Interval.** A poll every 30 s, set with `--interval` (minimum 10 s). One poll costs two `gh`
  calls, about 240 API calls an hour per watch, well inside GitHub's 5,000 an hour.
- **Retries.** A failed `gh` call is retried at the next poll. After 5 failures in a row, the
  watch prints `GITHUB ERROR · failed 5 times in a row: <request>: <status> · retrying` once and
  keeps polling. The next success prints the state again. Fewer than 5 failures print nothing and
  keep the state, so a short outage causes no line.
- **Conflicting files.** `git merge-tree` runs only when the state turns `CONFLICT`. Its result is
  printed with that line.

### 5.6 The rules (CE-08W.4)

**`CLAUDE.md`.** The section "CI minutes" becomes "CI and pull requests":
- runner minutes are free (the repository is public), so push whenever CI feedback helps;
- run cheap, targeted checks locally (no full `cargo xtask gate` before every push);
- subagents never push;
- after opening or pushing to a pull request, watch it with
  `cargo xtask pr-watch <n>` under Monitor (`timeout_ms` at its maximum), and re-arm the Monitor
  when it expires until the watch ends;
- as built: on Windows a running watch locks the xtask binary of its worktree, so stop the
  Monitor before a local `cargo xtask` command that rebuilds xtask (after changing xtask or
  merging `origin/main`) and re-arm it afterwards;
- report a pull request as finished only on `GREEN`, `WAITING FOR JANN` or `MERGED`, and keep the
  watch armed until the pull request is merged or closed, also while it waits for Jann;
- on `CONFLICT`, always, and on `BEHIND` (never shown for a pull request that waits for Jann):
  `git merge origin/main`, resolve, push. Never rebase a pushed branch. A behind pull request
  that waits for Jann is updated by Jann's "Update branch" when he approves;
- keep: no `needs-jann` by hand, and `platforms` by label only for the OS whose code the change
  touches (until P54).

**The "which command for what" table:**

| When | Command |
|---|---|
| Before a push | the checks of the task, or `cargo xtask gate --only <checks>` |
| After opening or pushing to a pull request | Monitor: `cargo xtask pr-watch <n>` |
| `FAIL` | read the digest, `gh run view --job <id> --log-failed` if more is needed, fix, push |
| `BEHIND` / `CONFLICT` | `git fetch origin && git merge origin/main`, resolve, push |
| `PENDING` for a long time | nothing; a stuck run shows as `FAIL` (cancelled or timed out) |
| `WAITING FOR JANN` | report it; keep the watch armed; act only on a later `CONFLICT` or `FAIL` |
| `GREEN` / `MERGED` | finish: status, memory, clean-up |

**Dropped:**
- "minutes are paid";
- "never re-run CI on a commit that did not change": still pointless, but no longer a rule;
- "edit the description at most once more";
- "merge `main` only when next to merge": the watch now says when.

**`CONTRIBUTING.md` §1.** The paragraph "the runs cost money" becomes: push when it helps, merge
`main` when the watch says behind or conflict.

**The theos-phase skill, step 3.** The sentence on costs is replaced by the watch rule.

**`docs/gate.md` §1.** The prices of the Windows and macOS minutes are removed. The reason
becomes run time and the per-OS build, until P54 changes the trigger.

### 5.7 How each AC is proven

| AC | Proof |
|---|---|
| CE-08W.1 | Loop tests with `FakeGitHub` and a scripted sequence of snapshots: the first line comes before any change, one line per change, nothing for an unchanged snapshot, and the loop stops on merged and on closed. A test that `pr-watch` without a number uses `branch_pr` |
| CE-08W.2 | `state` and `events` unit tests for each row of §5.3, including `approval` red with `needs-jann` (waiting), red without it (fail), `UNKNOWN` mergeability (pending), no checks yet (pending), and `CONFLICT` with the files from a fixture `merge-tree` output. `digest` tests on fixture logs: a gate verdict table, a nextest failure, a cargo error |
| CE-08W.3 | Loop tests: a new head commit clears earlier failures; 4 failed calls print nothing, 5 print one error, then a success prints the state; the loop never ends on an error |
| CE-08W.4 | The diff of the three documents and `docs/gate.md`. The existing `lints` and `docs` checks keep the documents consistent |

A live run on this phase's own build PR goes in the PR description: the lines the watch printed
from push to merge. As built, #106's watch found two real conflicts with `main` (after #95,
#98–#101 and after #102 merged), followed each merge of `origin/main` to `WAITING FOR JANN`, and
ended on `MERGED`.

## 6. Interfaces

- `cargo xtask pr-watch [<pr>] [--interval <seconds>]`.
- The line format of §5.3 (`pr #<n> · <STATE> · …`). P54 and future skills may match on the state
  word.
- `PullRequests::{pr_state, checks, branch_pr, failed_log}`, for other xtask commands.

## 7. Risks

| Risk | Mitigation |
|---|---|
| A session forgets to start the watch | The rule, the skill step and the table. Jann chose a rule over a hook |
| Monitor expires after at most 30 minutes | The watch prints its state when it starts, so re-arming loses nothing. The rule says to re-arm |
| `mergeStateStatus` is `UNKNOWN` for a while after every push | Pending, not a verdict (§5.3) |
| Several sessions merge `main` at once after one merge | Each merge is one free CI run. Auto-merge takes the first that is green and up to date, and the others see `BEHIND` again |
| Log formats change, and the digest misses a reason | The `FAIL` line always carries the link. A digest that finds nothing says so |
| `gh` output fields change between versions | Parsing fails loudly (`Error::Parse`) and is retried, then reported (§5.5) |

## 8. Review Focus — inputs most likely to break it

- `approval` red while `needs-jann` and `approved` are both on: a fail, not waiting, because the
  check re-runs after `approved`.
- A check that is `cancel` because a newer push superseded it: on the old head only. The new head
  starts afresh.
- A pull request with no checks at all (a draft, or before the workflows start).
- `mergeable` `MERGEABLE` with `mergeStateStatus` `BLOCKED` (required checks pending): pending, not
  behind.
- `platforms result / windows` as a commit status in `fail`: a `FAIL` with the status's
  description and link.
- `pr-watch` on a branch with no pull request: exit 1 with "no pull request for branch <name>".
- Windows: the loop, `gh` calls and `git merge-tree` without a shell.

## 9. Rulings (Claude's calls)

- Ruling: `WAITING FOR JANN` counts as finished for the session's report, but the watch stays
  armed — Jann decided that sessions resolve conflicts and he only updates — a session that ends
  anyway leaves a later conflict for the next session or Jann.
- Ruling: `GREEN` and `WAITING FOR JANN` need GitHub's `mergeStateStatus` and one stable poll
  rather than a list of expected workflows — no list to keep in step with the workflows — a
  non-required check that registers more than one poll late can be missed by a `GREEN` line; it
  still turns the state to `FAIL` later, because the watch keeps going.
- Ruling: poll every 30 s instead of using webhooks — no server, and well inside the API limits —
  a state change is seen up to 30 s late.
- Ruling: a digest of at most 10 lines, link always — enough to act on most failures, short enough
  for a notification — a session reads the log via the link when it needs more.
- Ruling: one watch per pull request, no multi-PR mode — a session works on one PR at a time —
  several Monitors when it does not.

## 10. Left to the builder

- The exact wording of each line, within the shape of §5.3.
- How `failed_log` gets the job id from the check's link.
- Whether `PENDING` lines show the names of the checks still running.

## 11. Later (not in P53)

- P54: `platforms` on every pull request that touches code.
- A summary of what changed since the last line (for example "2 new commits on main").
