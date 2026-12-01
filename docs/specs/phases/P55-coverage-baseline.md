# P55 · Coverage without a cold baseline — phase spec

Status: proposed 1 Dec 2026 · repo of the build: `theos-editor`
Source: `docs/specs/00-umbrella.md` §3 P55, added by umbrella version 13 together with this spec,
which also rewords CE-08C.2. Scope and acceptance criteria come from there; this spec decides how.

## 1. Goal

A pull request that changes only specs and gate documents reports in about five minutes, and a
code pull request whose base has no cached coverage baseline pays for the baseline's own crates
only, not for every dependency again. After P55:

- a pull request that changes only non-code paths and the gate documents (the umbrella spec,
  `docs/gate.md`) runs `commit-msg`, `lints`, `ac-trace` and the gate's own tests, and nothing
  else;
- `coverage` builds a missing baseline in the build directory its head measurement already
  filled;
- runs of `main` start when their push lands, so the baseline of each new `main` commit is cached
  within about ten minutes.

## 2. Acceptance criteria (verbatim from the umbrella)

**CE-08V Coverage without a cold baseline**
- CE-08V.1 `gate/code-paths.toml` lists the gate documents: the umbrella spec and `docs/gate.md`,
  which only the gate's own checks and tests read. A pull request or local branch that is not a
  `phase/` branch, whose changed paths all match the non-code list or the gate documents, at
  least one of them a gate document, and none of the always-code list besides them, runs
  `commit-msg`, `lints`, `ac-trace` and `test` for the gate package (`xtask`) only, and reports
  every other check as not needed with the reason; `docs/gate.md` says for each such check why
  a change to these paths cannot affect it.
- CE-08V.2 When the coverage baseline of the merge base is not cached, `coverage` builds it in the
  build directory the head's measurement used, after the head's coverage has been read, so that
  no dependency the head built is built again; the head's verdict and the stored baseline are the
  same as before.
- CE-08V.3 Runs of `ci` for pushes to `main` start at once and never wait for or cancel each
  other; runs for a pull request still cancel the older run of the same pull request.

**Reworded by umbrella version 13:** CE-08C.2 now sends a pull request whose changed paths are
all non-code or gate documents to CE-08V.1, instead of to "every check".

## 3. Scope

In scope:
- `gate/code-paths.toml`: a list `gate_docs`. `xtask/src/code_paths.rs` reads it, and
  `xtask/src/scope.rs` gets a third scope, `GateDocs`. `gate`, `needs` and `ui` decide through
  `scope::runs` as today;
- `cargo_cmds::test` with a package selection, so that `test` under `GateDocs` runs
  `-p xtask`;
- `checks::coverage::baseline::measure_with`: the build directory;
- the `concurrency` group of `.github/workflows/ci.yml`;
- `docs/gate.md` §1: the new scope, with a reason per skipped check; the always-code and
  gate-document lists exactly as in `gate/code-paths.toml` (as CE-08C.4 asks for the other lists).

Out of scope:
- `CONTRIBUTING.md`, `.github/pull_request_template.md` and other files that the gate's tests
  read: they stay code (§11);
- the coverage thresholds, the baseline's cache key, `platforms` and the slow tests (P52).

## 4. Decisions

### 4.1 Decided by Jann (1 Dec 2026)

Of four fixes, A (only the checks that read what changed), C (a warm baseline) and D (`main` runs
that do not queue), in one small phase. B (skip the baseline when no Rust changed) is not needed
once A is in.

### 4.2 Measurements (1 Dec 2026)

`coverage` of #94 (run 46646088097), which changes `docs/specs/00-umbrella.md`,
`docs/specs/phases/P52-fast-slow-tests.md` and `docs/status.md`:

| Phase | Time |
|---|---|
| Setup | 1 min |
| Head build, instrumented (dependencies from `rust-cache`) | 4.6 min |
| Head tests | 2.5 min |
| Baseline build in `target/xtask/coverage/target`, empty | 9.4 min |
| Baseline tests | 2.5 min |
| **Total** | **19.5 min** |

The `main` run of the base commit 91bd4303 was pushed at 12:12 and started at 12:37: it waited
behind the run of 92adf827, which took 45 minutes because of the slow tests. Meanwhile #94–#99
each measured the same baseline in their own cache scope, which no other pull request can read.
On #97, which changes only `docs/status.md`, `coverage` took seconds (docs-only scope).

**Who reads the gate documents.** Of the code, only xtask does:
- `xtask/src/umbrella.rs` (`include_str!` of the real umbrella in its tests) and
  `checks::ac_trace` read the umbrella;
- `xtask/tests/gate_doc.rs`, `approval.rs` and `settings.rs` read `docs/gate.md`;
- `lints` keeps the documents and lists in step.

No member of `crates/` reads them, and neither does `clippy`, `docs`, `deny`, `engine-free`,
`fmt`, `ui` or the slow tests.

### 4.3 Approaches considered

**A, which checks run:**

| | What | Verdict |
|---|---|---|
| **1** | A third scope, `GateDocs`, from a `gate_docs` list in `gate/code-paths.toml`: the checks that read gate documents run, `test` for `xtask` only | **Chosen.** One more list in the file that already decides scope, and one more arm in `scope::runs` |
| 2 | Inputs per check, each check listing the globs it reads | Rejected for now: the right long-term shape, but every check needs an exact list, and a gap gives a false green. That is the risk Jann declined for the input cache of P52 |
| 3 | Move the umbrella and `docs/gate.md` to the non-code list | Rejected: a pull request could break the gate's tests or `ac-trace` without either running |

**C, where a missing baseline is built:**

| | What | Verdict |
|---|---|---|
| **1** | The work tree of the merge base is built with `--target-dir` set to the head's build directory, after the head's result is stored | **Chosen.** The dependencies are the same packages with the same flags, so cargo reuses them. The workspace crates have other paths in the work tree, so they are other units and do not overwrite the head's |
| 2 | Restore a cached baseline build directory from `main` | Rejected: a second large cache, saved on `main` only, for a case that D makes rare |

**D:**

| | What | Verdict |
|---|---|---|
| **1** | The `concurrency` group carries the commit for a push (`github.sha`) and the pull request number for a pull request | **Chosen.** One line |
| 2 | No `concurrency` for pushes | Rejected: the group stays for pull requests, and one expression covers both |

## 5. Design

### 5.1 Parts, and the tool or crate each one uses

| Part | Tool / crate |
|---|---|
| The `gate_docs` list | `toml` + `globset`, the same reader as `non_code` and `always_code` (`code_paths.rs`) |
| The scope | `scope.rs`, one more enum arm, decided in `decide` |
| `test` for one package | `cargo nextest run -p xtask` and `cargo test --doc -p xtask`, through `cargo_cmds::test` |
| Warm baseline | `cargo llvm-cov … --target-dir <head's>`, the existing `llvm_cov_command` |
| `main` runs side by side | GitHub Actions `concurrency.group` |

All of it is configuration or one more case in existing code.

### 5.2 The `GateDocs` scope (CE-08V.1, CE-08C.2)

- **`gate/code-paths.toml`** gets `gate_docs = ["docs/specs/00-umbrella.md", "docs/gate.md"]`.
  The two paths stay in `always_code` too, so every other rule still treats them as code.
- **`scope::decide`**, in order:
  1. as today: an unreadable list, a `phase/` branch or no changed path gives every check;
  2. every path non-code (and not always-code) gives `DocsOnly`;
  3. **new:** every path either non-code-and-not-always-code or in `gate_docs`, with at least one
     in `gate_docs`, gives `GateDocs`;
  4. anything else gives every check.
- **`scope::runs`** under `GateDocs` lets through `commit-msg`, `lints`, `ac-trace`, `test` and
  `tools`, which installs what they need. Everything else is not needed, with the reason
  `GATE_DOCS_REASON`: "the change touches only non-code paths and gate documents, which only the
  gate's own checks and tests read (docs/gate.md §1)".
- **`test` under `GateDocs`** runs `cargo_cmds::test` with `-p xtask` instead of `--workspace`.
  Its summary line says so: "test: the gate package only (gate documents changed)".
- **The jobs.** `coverage` and `ui` report not needed, as on a docs-only pull request. `test`
  builds only xtask's test targets and installs no GUI packages: `xtask needs` learns that `test`
  under `GateDocs` builds no Tauri crate. `gate` runs `lints`, `ac-trace` and `commit-msg`.
  `lints` and `ac-trace` read the shared workspace view (`xtask/src/view/`, `cargo check
  --workspace --all-targets`), and `ac-trace` collects tags from every crate, so `gate` still
  installs the GUI packages and checks the whole workspace. That took about 4 minutes on #94,
  which is the long pole of a gate-document pull request after P55.
- **The ruleset and the required checks** do not change. Every job still reports.

### 5.3 The warm baseline (CE-08V.2)

`baseline::measure_with` passes the head's build directory (`target/llvm-cov-target`, the
directory `cargo llvm-cov` used for the head) as `--target-dir`, instead of
`target/xtask/coverage/target`. The head's `llvm-cov` export is parsed into
memory before `measure_with` runs, so reusing the directory loses nothing. A pull request still
does not write its head result to the coverage cache: only a push to `main` stores (`stores_head`),
and on such a push the merge base is the head, so no baseline is measured at all. The builder confirms with a probe that cargo reuses the dependencies:
the log of the baseline build compiles only workspace crates.

Expected: a baseline miss costs about 3 min of workspace crates and 2.5 of tests instead of 9.4
and 2.5.

### 5.4 `main` runs side by side (CE-08V.3)

```yaml
concurrency:
  group: ${{ github.workflow }}-${{ github.event.pull_request.number || github.sha }}
  cancel-in-progress: ${{ github.event_name == 'pull_request' }}
```

- **Pushes.** Each push to `main` has its own group, so it starts at once and nothing cancels it.
- **Pull requests.** These keep their group per number.
- **Manual runs.** `workflow_dispatch` gets one group per commit, which cancels nothing either.
- **Caches.** Two `main` runs may finish their `rust-cache` save together. Only one key wins, and
  the other save is skipped, which is harmless.
- **xtask's workflow tests** that pin the `concurrency` block are updated to the new group.

### 5.5 `docs/gate.md`

§1 gets the gate-documents scope beside the docs-only rule:
- the `gate_docs` list;
- which checks run;
- for every check that does not run, why a change to the umbrella or `docs/gate.md` cannot affect
  it, because none of them reads either file (§4.2);
- the coverage baseline paragraph, which now says the baseline is built in the head's build
  directory;
- the concurrency of `main` runs.

### 5.6 How each AC is proven

| AC | Proof |
|---|---|
| CE-08V.1 | `scope` unit tests: umbrella only gives `GateDocs`; umbrella + `docs/status.md` gives `GateDocs`; `docs/status.md` only gives `DocsOnly`; umbrella + an `.rs` file gives every check; umbrella on a `phase/` branch gives every check; `gate_docs` unreadable gives every check. `runs` tests for every check under `GateDocs`. A `cargo_cmds::test` test that the gate-package form uses `-p xtask`. A `gate_doc.rs` test that `docs/gate.md` lists `gate_docs` as the file does. Evidence: the next spec PR's run |
| CE-08V.2 | A `baseline` unit test with the recording `Llvm` fake: `measure_with` gets the head's build directory, and runs after the head's export is parsed. Evidence: the build PR's run log shows the baseline compiling only workspace crates (the build PR changes `xtask`, so it gets a baseline miss whenever the base is fresh; if the run hits the cache, a manual run with the cache key removed shows it) |
| CE-08V.3 | The workflow-shape test of `ci.yml`'s `concurrency`. Evidence: two merges to `main` within minutes, whose runs overlap |

## 6. Interfaces

- `gate/code-paths.toml` `gate_docs`: a future document that only the gate reads is one more
  line.
- `scope::Scope::GateDocs` and `GATE_DOCS_REASON`, for `gate`, `needs` and `ui`.
- `cargo_cmds::test(ci, packages)`.

## 7. Risks

| Risk | Mitigation |
|---|---|
| A crate in `crates/` starts to read a gate document | §4.2 lists the readers. A test in `xtask` scans every `include_str!`, `include_bytes!` and `read_to_string` of a literal path in the workspace (with `syn`, like `checks::slow::includes`) and fails when a member other than `xtask` names a `gate_docs` path |
| The head's build directory holds a stale unit after the baseline | The head's result is stored first, and the next run starts from `rust-cache`, which cleans workspace units |
| Two `main` runs store the same coverage baseline key | Same key, same content, so the second save is skipped |

## 8. Review Focus — inputs most likely to break it

- A spec PR that also touches `docs/status.md`: `GateDocs`, not every check.
- A spec PR on a `phase/` branch: every check.
- A PR that changes only `docs/gate.md` and `gate/code-paths.toml`: every check, because
  `gate/**` is code.
- A PR that changes `docs/specs/phases/P55-…md` only: `DocsOnly`, as today.
- The `ui` job under `GateDocs`: not needed, no Node install.
- The `test` job under `GateDocs`: no GUI packages; the `gate` job: GUI packages, as for `lints` today.
- `coverage` on a code PR whose base baseline is cached: unchanged, no baseline build.
- A local `cargo xtask gate` on a spec branch: the same `GateDocs` scope.

## 9. Rulings (Claude's calls)

- Ruling: `gate_docs` holds only the umbrella and `docs/gate.md` — they are what spec PRs change;
  `CONTRIBUTING.md` and the PR template are read by the gate's tests too but change rarely — a
  `CONTRIBUTING.md` PR still runs every check.
- Ruling: `test` runs xtask's tests in full rather than only those that read a gate document — no
  list of tests to keep — about a minute more than the minimum.
- Ruling: a guard test for readers of gate documents outside xtask, instead of trusting the list
  in §4.2 — the risk of a silent false green is exactly what Jann declined in P52 — one more small
  `syn` scan.

## 10. Left to the builder

- The exact reason texts and summary lines.
- Whether `tools` installs only `cargo-nextest` under `GateDocs`.
- The exact form of the guard test, sharing `checks::slow::includes` where it fits.

## 11. Later (not in P55)

- Inputs per check (approach A2), if more documents join the list.
- `CONTRIBUTING.md` and the PR template as gate documents.
