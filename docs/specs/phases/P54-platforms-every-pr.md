# P54 · Platforms on every pull request — phase spec

Status: proposed 1 Dec 2026 · repo of the build: `theos-editor`
Source: `docs/specs/00-umbrella.md` §3 P54, added by umbrella version 12. Scope and acceptance
criteria come from there; this spec decides how.

## 1. Goal

Windows and macOS on Apple silicon are checked on every pull request that touches code, not only
weekly or when someone adds a label. Their runners are free now that the repository is public. The
checks stay not required, so a slow Windows run never holds a merge. P53's watch reports them, so
a red OS check is seen, also when auto-merge merged the pull request before the OS run finished.

After P54:
- every push to a pull request that touches code (the scope rule of CE-08C.2, as `xtask` decides
  it) starts the `windows` and `macos` jobs of `platforms`; a newer push cancels the older run of
  the same pull request and OS;
- a pull request that changes no code starts no OS job; the labels `windows` and `macos` still
  start one on request;
- `cargo xtask pr-watch` reports the OS checks before and after the merge;
- G2, `docs/gate.md` §1, `CLAUDE.md` and `CONTRIBUTING.md` say so, and no longer send OS checks
  through labels.

## 2. Acceptance criteria (verbatim from the umbrella)

**CE-08P Platforms on every pull request**
- CE-08P.1 `platforms` runs its `windows` and `macos` jobs on every push to a pull request that
  touches code (the scope rule of CE-08C.2), besides the weekly, label and manual runs; a newer
  push cancels the older run of the same pull request and OS; the Intel macOS tests stay on
  demand and before releases.
- CE-08P.2 G2 and `docs/gate.md` §1 say that Windows and macOS on Apple silicon are checked on
  every pull request that touches code, not as required checks.

## 3. Scope

In:
- `.github/workflows/platforms.yml`: the pull request trigger, the `select` job, the concurrency
  group, the status steps, the header comment.
- `xtask/src/platforms.rs`: the selection for a push to a pull request, from the run's scope.
- `xtask/src/watch/`: the `MERGED` line names the checks still running; the mode `--after-merge`.
- `xtask/tests/workflows.rs`: the structure tests of `platforms.yml`.
- Docs: G2 of the umbrella, `docs/gate.md` §1 (the `platforms` paragraph), `CLAUDE.md` ("CI and
  pull requests", the command table, "Code conventions"), `CONTRIBUTING.md` §4.

Out:
- Making any OS check required (fixed by the umbrella).
- Splitting the slow tests over several OS jobs as P52 does on Linux.
- Intel macOS on pull requests (fixed by the umbrella: on demand and before releases).
- A `platforms` run on pushes to `main`.
- Fixing the macOS failures of the current weekly run (#103 and later fixes do that).

## 4. Decisions

### 4.1 Decided by Jann (1 Dec 2026)

| Question | Decision |
|---|---|
| How `platforms` decides "touches code" | `select` asks `xtask`: the scope of the run (`scope::for_run`), and an OS runs when any of its checks runs under that scope (`needs::needed_under`). No path filter in YAML. |
| Labels `windows` / `macos` | Kept, as a deliberate request on any pull request (every selected check runs, as today). Sessions add one only when Jann asks. |
| Build cache of pull request runs | Restore only, as today: the schedule saves one cache per OS; pull request, label and manual runs restore it and save nothing. |
| A red OS run after auto-merge | The watch reports it: the `MERGED` line names the OS checks still running, and `pr-watch --after-merge` watches them to the end. |

### 4.2 Measured (1 Dec 2026)

Runs of `platforms` started by labels, with the build cache of the last scheduled run where one
existed:

| Run | OS | Setup | `gate --only` | Job | Note |
|---|---|---|---|---|---|
| 46631847090 (P07) | windows | 1.2 min | 20 min | 22 min | slow tests not needed |
| 46645160216 (P31) | windows | 2.9 min | 70 min | 75 min | slow tests ran (generator change) |
| 46631847783 (P07) | macos | | | 24 min | red |
| 46645159115 (P31) | macos | 1.8 min | 55 min | 58 min | red |
| 46443030319 (schedule) | windows / macos | | | 48 / 52 min | macOS red |

- A pull request run follows the slow-test rule of `docs/gate.md` §1: `cargo xtask gate` hands
  `slow-tests` the event, so the slow tests run only when the change can alter their outcome. Most
  code pull requests therefore take about 20–25 minutes on Windows; a generator change about 75.
- The required checks are Linux only and take about 10–15 minutes. A pull request waits for them
  only: auto-merge fires when they are green, usually before the OS runs end.
- No Windows or macOS build cache is in the repository's cache list today: the Linux caches fill
  about 10 GB, GitHub's limit, and the weekly OS caches were evicted within days. Pull request runs
  restore what is left and otherwise build cold. That costs time but holds no merge.
- The scheduled macOS run is red at the moment. Until it is fixed, every code pull request shows a
  red `macos` (see §7).

### 4.3 Approaches considered

| Part | Options | Chosen |
|---|---|---|
| "Touches code" | (a) `xtask platforms` asks the scope; (b) `paths:` filters in YAML; (c) always start both jobs and let `gate --only` report "not needed" | (a): one rule for `ci`, `gate`, `needs` and `platforms` (CE-08C.2, and P55's gate-documents scope once merged); (b) is a second list that drifts; (c) costs a runner and two pending checks on every docs pull request |
| Labels | keep / drop | keep: no cost, already built, the only way to run an OS on a docs pull request with a status on it |
| Cache | restore only / each pull request saves per OS / warm the cache on pushes to `main` | restore only: an OS cache is 2–3 GB; saving per pull request or per `main` push evicts the Linux caches the required checks need, and those must stay fast |
| Commit statuses `platforms result / <os>` | keep / drop | keep: a label run on the same commit is a second run of the workflow, and the pull request page shows one run per workflow and commit; the statuses keep every OS visible, and the watch already reads them |
| After the merge | watch keeps polling / separate mode / accept the gap | separate mode: CE-08W.1 says the watch ends when the pull request is merged, so the default watch keeps ending there and names what is still running; `--after-merge` follows on |

## 5. Design

### 5.1 Parts, and the tool or crate each one uses

| Part | Tool |
|---|---|
| Trigger and cancellation | GitHub Actions `on: pull_request` types and `concurrency` (no custom code) |
| Which OS a run runs | `xtask platforms` (existing), now asking `scope::for_run` and `needs::needed_under` (existing) |
| Changed paths | `xtask::changes::of_pull_request_against_main` (existing, git) |
| Statuses | `gh api` in the workflow (existing steps), guarded for fork pull requests |
| Watch after merge | `xtask::watch` (existing), `gh pr checks` (existing reader) |
| Structure tests | `xtask/tests/workflows.rs` with the YAML crate it uses today |

No new crate and no new parser.

### 5.2 The workflow

`on.pull_request.types` becomes `[opened, synchronize, reopened, labeled]`.

`select` runs:
- on `schedule` and `workflow_dispatch`, as today;
- on a pull request event whose action is not `labeled`;
- on a `labeled` event whose label is `windows` or `macos` (as today; every other label, such as
  `needs-jann` or `approved`, skips `select` and builds nothing).

`select` now checks out with `fetch-depth: 0`, because the scope reads the changed paths since the
merge base with `origin/main` (as the jobs of `ci` do). It still runs the cached xtask binary
through `.github/actions/xtask` and builds no workspace.

`platform` keeps its job-level concurrency group
`platforms-<pull request number or run id>-<os>` with `cancel-in-progress` on pull requests. A push
run and a label run of the same pull request and OS share the group, so the newer one cancels the
older one: a new push cancels the run of the old head (CE-08P.1), and a label added while a push
run is running restarts that OS on the same commit, which costs time only.

The status steps (`platforms result / <os>`) run only when the pull request comes from this
repository (`github.event.pull_request.head.repo.full_name == github.repository`): on a fork pull
request GitHub gives a read-only token, the `gh api` call would fail and turn the job red. A fork
pull request still shows its `windows` and `macos` check runs.

Caches: unchanged. `save-cache` stays `github.event_name == 'schedule'` for the Rust build and the
UI cache.

The header comment says all of this: the push trigger and the scope, the labels as a request, the
cancellation, the fork guard, and why pull request runs save no cache.

### 5.3 `xtask platforms`

`select` gets the run's scope. Today it maps the event to OS entries from the payload alone. After
P54:

| Event | Platforms |
|---|---|
| `schedule` | `windows`, `macos` |
| `workflow_dispatch` | the ones whose input is true (`windows`, `macos`, `macos_intel`) |
| `pull_request`, action `labeled` | the one the label names, `windows` or `macos` |
| `pull_request`, any other action | `windows` and `macos`, each when any of its checks runs under the run's scope (`needs::needed_under(scope, root, checks)`) |
| anything else | none |

The scope is `scope::for_run(root, ci)`, the same call `gate` and `needs` make, so a pull request
that changes only non-code paths creates no OS job, and every doubt (paths that cannot be read, a
`phase/` branch, no changed path) selects both. `macos-intel` is never selected by a pull request.

Shape (the builder may adjust names): `select(event: &PlatformEvent, runs: &dyn Fn(&[Check]) ->
bool) -> Vec<&'static Platform>`, where `runs` answers whether any of the checks runs. `run` builds
`runs` from `scope::for_run` and `needs::needed_under` and is the only place that touches git; the
selection stays a pure function that the unit tests drive with fixed answers. `Platform.checks`
becomes a list of `Check` values (or is parsed into one) so it can be asked about; the matrix JSON
keeps the comma-separated string the workflow passes to `gate --only`.

With P55 merged, a pull request that changes only non-code paths and gate documents selects both
OSes (their `test`, `lints` and `ac-trace` run under the gate-documents scope), and `gate --only`
inside the job runs only those. Without P55, such a pull request is code and runs every check.
Either way `platforms` follows the scope; it does not name scopes itself.

### 5.4 The watch after the merge

CE-08W.1 says the watch ends when the pull request is merged or closed. It still does. What
changes:

- When the pull request is merged and checks of its head commit are still pending, the last line
  says so: `pr #<n> · MERGED · still running: windows, platforms result / macos · watch them:
  cargo xtask pr-watch <n> --after-merge`. Without pending checks, the line is as today.
- `cargo xtask pr-watch <n> --after-merge` watches the checks of the head commit of a merged pull
  request until none is pending, with the same polling, retries and digest as P53. It prints
  `PENDING · <done>/<all> checks` as P53 does, a `FAIL` line with the digest for every check that
  fails (action: `fix on a new branch from main`), and ends with `pr #<n> · AFTER MERGE · all <n>
  checks passed` or `pr #<n> · AFTER MERGE · <k> failed`. On an open pull request it says that it
  is for merged pull requests and ends; on a closed one it ends at once.
- `CLAUDE.md`: a `MERGED` line that names running checks is followed by a Monitor on
  `pr-watch <n> --after-merge`; a red OS check after merge is fixed in a pull request of its own,
  and listed in `docs/status.md` under "Needs Jann" until it is.

A cancelled or timed-out OS job finishes as `cancel` or `fail`, so `--after-merge` always ends:
the OS jobs time out after 150 minutes.

### 5.5 The documents (CE-08P.2)

- G2: "Every PR is checked on Linux; Windows and macOS on Apple silicon are checked on every PR
  that touches code, weekly, on demand (a label on the PR) and before every release, and macOS on
  Intel on demand and before every release; only the Linux checks are required (`docs/gate.md`
  §1)."
- `docs/gate.md` §1, the `platforms` paragraph: the jobs run on every push to a pull request that
  touches code (the rule under "Pull requests that change no code", decided by `cargo xtask
  platforms`), weekly, on a label and on demand; a newer push cancels the older run of the same
  pull request and OS; they are not required checks, a pull request does not wait for them, and
  the watch reports them before and after the merge; pull request runs restore the build cache of
  the last scheduled run and save none. "(until P54 changes the trigger)" goes.
- `CLAUDE.md`: the label rule in "CI and pull requests" becomes "OS checks run on every pull
  request that touches code; never add the labels `windows` or `macos` and never start `platforms`
  by hand unless Jann asks"; the command table gets the `--after-merge` row; "Code conventions"
  no longer says that a pull request with OS-specific code gets a label.
- `CONTRIBUTING.md` §4: tests run on Windows and macOS on every pull request that touches code,
  weekly, on demand and before every release.

### 5.6 How each AC is proven

| AC | Proof |
|---|---|
| CE-08P.1 | Unit tests of `platforms::select`: `synchronize`, `opened` and `reopened` with code select `windows` and `macos`; with docs only select none; a `labeled` event selects its label's OS whatever the scope; no pull request event selects `macos-intel`; schedule and manual runs as today. A test of `run` in a git test repository (as `scope.rs` tests do) shows a code change and a docs-only change selecting both and none. `workflows.rs`: `platforms.yml` has the four pull request types, the `select` condition above, `fetch-depth: 0` on `select`, the concurrency group keyed by pull request number and OS with `cancel-in-progress` on pull requests, `save-cache` only on the schedule, the fork guard on both status steps. Live: the build PR's own pushes start both OS jobs (the PR changes code), and its description links the runs. |
| CE-08P.2 | A test in `xtask/tests/gate_doc.rs` (or beside it) that reads G2 of the umbrella and the `platforms` paragraph of `docs/gate.md` §1 through the Markdown reader and asserts that each says Windows and macOS on Apple silicon are checked on every pull request that touches code and are not required; and that neither says "until P54". |
| (watch) | Watch tests with the fake GitHub: a merged pull request with pending checks prints the `still running` line; `--after-merge` prints `PENDING`, a `FAIL` with the digest and the final line, and ends on an open or closed pull request as §5.4 says. These carry no AC tag of their own beyond `// AC: CE-08P.1` where they prove that the OS runs are reported. |

## 6. Interfaces

- `xtask::platforms::select` takes the run's answer to "does any of these checks run" (§5.3).
  `PLATFORMS` stays the one table of OS runners and checks.
- `cargo xtask pr-watch <n> --after-merge` and the `MERGED · still running` line, for sessions and
  for the theos-phase skill.
- The commit statuses `platforms result / <os>` keep their names; `release.yml` is unchanged.

## 7. Risks

- **macOS is red today.** Every code pull request will show a red `macos` until the weekly
  failures are fixed (#103 and later). The checks are not required, so nothing is held, but the
  watch prints `FAIL` for it on every pull request. Mitigation: land the macOS fixes first, or
  accept the noise for a few days; the build PR says which.
- **macOS concurrency.** A public repository runs at most 5 macOS jobs at a time; several sessions
  pushing at once queue their macOS runs. Not required, so nothing is held.
- **Cache pressure.** Pull request runs save nothing, so the Linux caches are untouched; the cost
  is cold OS builds (about 10 more minutes).
- **Cancelled runs** write `error` to the old head's status; P53's rule that a newer `pending`
  cannot be overwritten holds, because the group starts the newer job only after the cancelled
  one has finished.
- **Fork pull requests** get no `platforms result / <os>` statuses, only the check runs.
- **P55 merges in parallel** and changes `scope.rs`, `needs.rs` and `docs/gate.md` §1. Whichever
  merges second merges `origin/main` and keeps both sides; `platforms` asks the scope through
  `needs::needed_under` and so picks up P55's scope without naming it.

## 8. Review Focus — inputs most likely to break it

- A `labeled` event for a label other than `windows`/`macos` (`needs-jann`, `approved`): must
  start nothing and cancel nothing.
- A pull request whose first push is docs only and a later push adds code (the scope is the whole
  pull request since the merge base, so the later push selects both).
- A `phase/` branch with only docs changes: every check, so both OSes.
- `select` without history (shallow checkout): the merge base fails, the scope says "every check",
  both OSes run; `fetch-depth: 0` keeps that from being the normal path.
- Two pushes in a row: the first run's jobs are cancelled and write `error` on the old head only.
- A label added while the push run of that OS is running on the same commit.
- A fork pull request: no status step runs; the job stays green when its checks pass.
- `--after-merge` on a merged pull request whose OS run never started (no pending check): ends at
  once with the final line.
- The Ui check under a scope that runs it while `editor-ui/` is missing (`needed_under` already
  handles it).

## 9. Rulings (Claude's calls)

- Ruling: keep the commit statuses `platforms result / <os>` — label runs still make a second run
  per commit, and the pull request page shows only one — two entries per OS on the watch
  (check run and status) when both fail.
- Ruling: `--after-merge` as a separate mode instead of a watch that runs on past the merge —
  CE-08W.1 says the watch ends on merge — the session needs a second Monitor after a merge with
  running checks.
- Ruling: `select` fetches full history — the scope needs the merge base, and the cost is seconds —
  none known.
- Ruling: no `platforms` run on pushes to `main` — not in the ACs, and the weekly run plus every
  pull request's run cover `main` — a break that only shows after two pull requests interact is
  found by the next pull request or the weekly run.
- Ruling: the status steps skip fork pull requests — a read-only token cannot write statuses —
  fork pull requests lack the status entries.

## 10. Left to the builder

- Exact Rust names of the `select` signature and of the event type.
- Wording of the header comment and of the doc paragraphs within §5.5.
- Whether `Platform.checks` becomes `&[Check]` or is parsed from the string.

## 11. Later (not in P54)

- Sharding the OS slow tests like P52 if Windows runs of generator changes stay over an hour.
- Saving OS caches on pull requests if the repository's cache limit grows.
