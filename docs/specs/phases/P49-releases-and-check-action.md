# P49 · Releases and the check action — phase spec

Status: proposed · 29 Nov 2026 · repo of the build: `theos-editor`
Changes: 30 Nov 2026, gate PR, task review of G7: the concurrency group of `release.yml` (§5.4) is
`release-${{ github.event.pull_request.number || github.ref }}-${{ github.event.label.name }}`, so
another label added to the pull request does not cancel a running dry run.
Changes: 30 Nov 2026, gate PR, final review round 1: §5.13 understated the cost of release-plz. Each
push to `main` also re-runs the release PR's full PR checks, up to twice.
Changes: 1 Dec 2026, gate PR: the creation rule has a ruleset of its own,
`gate/ruleset-tag-creation.json` (§5.8). A bypass actor bypasses every rule of its ruleset, so the
App on `tags` could also move and delete tags.
Changes: 2 Dec 2026, gate PR: `theos-editor` sets `changelog_update = true` in `release-plz.toml`
(§5.2). Without a file to change, release-plz opened no release PR before the first tag (first
run on `main` after #88: "the repository is already up-to-date"). git-cliff still writes the
section (§5.3).
Changes: 4 Dec 2026, gate PR: the commit's build script lives in the crate `theos-build` (G4,
umbrella version 17), a build-dependency of the binaries, because the gate forbids `include!` in
build scripts (`lints`: build-script code is the crate's own `build.rs` or `src/`) (§5.9).
Changes: 4 Dec 2026, as built (#121): the check action reads its tag from `$GITHUB_ACTION_PATH`
first and the `github.action_*` contexts only for a local action (§5.10: the contexts can hold the
caller's values); a ref must have the release-tag shape `vX.Y.Z` or `vX.Y.Z-rc.N`; `token` is
optional and defaults to the caller's workflow token, since the repository is public, so Jann's
only step is adding the job to tower-of-theos; exit 2 means a ref that is no release tag, a runner
without an archive or a `SHA256SUMS` without its line, and a missing release or failed download
fails with `gh`'s code.
Source: `docs/specs/00-umbrella.md` §3 P49, version 10. Scope and acceptance criteria come from
there, and so does the plan Jann settled on 12 Nov 2026; this spec decides how.

## 1. Goal

After P49, a release of `theos` and `theos-mcp` is one decision by Jann:

- every push to `main` keeps one release PR up to date with the next version and its
  `CHANGELOG.md` section, written from the Conventional Commits of the whole repository;
- merging that PR makes release-plz create one annotated tag `vX.Y.Z`;
- the tag starts `release.yml`. It tests on Windows, Linux, macOS on Apple silicon and macOS on
  Intel, builds the two binaries for Windows, Linux and macOS (one universal binary), and
  publishes them with `SHA256SUMS` in a GitHub Release. The notes are the changelog section, the
  macOS first-start steps, and a link to the run and the commit that built them. A `-rc.N` tag
  makes a pre-release.

`theos --version` and `theos-mcp --version` print the version, the commit, the data model's
`schema_version` and the generator protocol version.

tower-of-theos gets a GitHub Action, `actions/theos-check/` in this repository. It downloads the
released `theos` of the tag it is used at, runs `theos check`, and shows every finding as an
annotation on the file and line.

Two pull requests build it, in this order (umbrella P49, "Gate PR first"):

1. **Gate PR** `ci(release): the release pipeline (gate)`, on `gate/release-pipeline`. It holds
   every protected file of the pipeline: the workflows, the release-plz and git-cliff
   configuration, `CHANGELOG.md`, the tag ruleset, the xtask commands and their configuration
   tests, and the release documentation.
2. **Build PR** `feat(release): releases and the check action (P49)`, on
   `phase/P49-releases-and-check-action`. It holds `--version`, the check action, and the first
   version, `0.1.0-rc.1`.

## 2. Acceptance criteria (verbatim from the umbrella)

**CE-17 CLI and hook** (continued from P05: the check action)
- CE-17.3 A GitHub Action for tower-of-theos runs the released `theos check` and shows findings.

**CE-08R Release pipeline** (`docs/release.md`)
- CE-08R.1 Pushes to `main` keep one release PR up to date with the next version and a
  `CHANGELOG.md` section generated from the Conventional Commits since the last tag.
- CE-08R.2 Merging the release PR creates exactly one annotated tag `vX.Y.Z` on `main`; all
  crates carry that version; nothing is published to crates.io.
- CE-08R.3 The tag builds `theos` and `theos-mcp` for Windows, Linux and macOS (universal
  binary) with `--locked` and publishes them with `SHA256SUMS` in a GitHub Release whose notes
  are the changelog section, the macOS first-start steps and a link to the workflow run and the
  commit that built them.
- CE-08R.6 The release workflow runs the full test suite on Windows, Linux and macOS (Apple
  silicon and Intel) first and creates no release if any platform fails.
- CE-08R.4 A tag with `-rc.N` produces a GitHub pre-release.
- CE-08R.5 `theos --version` and `theos-mcp --version` print the version, the commit, the data
  model `schema_version` and the generator protocol version.

## 3. Scope

In scope:
- release-plz and its workflow, the changelog with git-cliff, `CHANGELOG.md` (§5.2, §5.3);
- `release.yml`: tests, builds, universal binary, checksums, notes, the release, and its dry run
  (§5.4);
- the shared per-OS step action, the `linux` entry of `xtask platforms`, `gate --every` and
  `ac-trace` on a tag (§5.5);
- the label `release` for dry runs on a pull request (§5.4);
- the xtask commands the workflows call (§5.6) and the gate's handling of the release PR (§5.7);
- the creation rule of the tag ruleset (§5.8);
- `--version` for both binaries (§5.9);
- the check action and its problem matcher (§5.10);
- the first version `0.1.0-rc.1` (§5.11);
- `docs/release.md`, `docs/gate.md` and `CONTRIBUTING.md` brought in line (§5.12).

Not in scope:
- the editor's installers and the About page (P18, CE-49);
- build provenance attestations: `release.yml` adds them once the repository is public
  (umbrella P49, `docs/release.md` §8);
- signing for Windows and macOS (`docs/release.md` §7, §8);
- adopting the action in tower-of-theos: after the first release, three steps by Jann (§8);
- the first release itself and every tag: Jann's (CLAUDE.md hard rule 8).

## 4. Decisions

### 4.1 Settled by Jann on 12 Nov 2026 (umbrella P49)

- The pipeline's protected files go in a gate PR before the build PR.
- Jann creates the GitHub App whose token release-plz uses, because pull requests and tags made
  with the workflow token start no workflows. The tag ruleset lets only that App create `v*`
  tags.
- The check action lives in this repository at `actions/theos-check/`, with a problem matcher
  for the lines `theos check` prints. tower-of-theos uses it at a release tag, and the tag
  selects the binary it downloads.
- Proof before the first release: configuration tests; `release.yml` also runs on its gate PR
  and on demand without creating a release, keeping its outputs as workflow artifacts; the real
  release PR appears once the gate PR is merged. Jann's `v0.1.0-rc.1` proves the tag, the
  GitHub Release and the pre-release end to end.

### 4.2 Decided by Jann on 29 Nov 2026

| Question | Decision |
|---|---|
| Commits that touch only `editor-ui/` (outside every crate) never reach release-plz's changelog (§4.3) | release-plz keeps the version, the release PR and the tag. git-cliff writes the `CHANGELOG.md` section from every commit of the repository, on the release PR's branch (§5.3) |
| The first release PR would propose `v0.0.0` (§4.3) | The build PR sets `[workspace.package] version = "0.1.0-rc.1"`, so the first release PR proposes exactly that (§5.11) |
| How `release.yml` shares the per-OS tests with `platforms.yml` | A composite action `.github/actions/os-checks` that both workflows use. `xtask platforms --all` gives `release.yml` every entry of the one OS table, which gains `linux` (§5.5) |
| Where `--version` takes the commit from | A build script runs `git rev-parse HEAD` and tells cargo to rebuild when the files that `git rev-parse --git-path` names change; `unknown` without git (§5.9) |

### 4.3 Probes (29 Nov 2026, release-plz 0.4.3, Windows 11, a scratch clone of `main`)

- **No crate is on a registry**, so release-plz runs with `git_only = true`: versions come from
  git tags matching `git_tag_name`. Without a matching tag a package counts as an initial release
  of its current version: `release-plz update` proposed `0.0.0` for every crate.
- **Per-package tag patterns.** Without a workspace `git_tag_name`, every package looks for
  `<package>-v<version>` tags. With `git_tag_name = "v{{ version }}"` in `[workspace]` every
  package reads the `v*` tags, and only the package with `git_tag_enable = true` creates one.
- **Shared version.** All crates inherit `[workspace.package] version`. `release-plz update`
  raised it once in the root `Cargo.toml` and updated `Cargo.lock`. Every crate then carries the
  new version.
- **Minor for features.** Below 1.0 release-plz bumps the patch for a `feat` by default.
  `features_always_increment_minor = true` gives the minor that `CONTRIBUTING.md` §5 asks for
  (`v0.0.0` → `0.1.0` in the probe).
- **The changelog follows package folders.** A `feat(ui)` commit that touched only `editor-ui/`
  and a `fix` that touched only `docs/` were missing from the section, even with every crate in
  `changelog_include`. release-plz takes into a package's changelog only commits that change its
  files or a dependency's (release-plz FAQ).
- **Tags are annotated.** release-plz 0.4.3 creates a tag through `POST /git/tags` with a
  message and then the ref (`release_plz_core/src/git/forge.rs`, `create_tag`: "Creates an
  annotated tag").
- **Releases only from a release PR.** With `release_always = false`, `release-plz release`
  releases only when the last commit on `main` comes from a pull request whose branch starts with
  `release-plz-` (release-plz docs, `release_always`). Without it, the first push after the gate
  PR would tag the current, untagged `0.0.0`.
- **Pins.** release-plz 0.4.3 (released 2 Nov 2026) and git-cliff 2.14.2 (released
  18 Sep 2026), both older than two weeks.

### 4.4 Approaches considered

| Question | Chosen | Rejected and why |
|---|---|---|
| Who writes the changelog section | git-cliff over all commits, on the release PR's branch, after release-plz (§5.3) | release-plz's own changelog: loses `editor-ui/`-only commits (§4.3). Editing by hand: easy to forget, and the next push rewrites it |
| Version and tag | release-plz, `git_only` (§5.2) | git-cliff `--bump` plus a hand-written PR and tag workflow: the umbrella and `docs/release.md` name release-plz, and it already handles the PR, the version group and the annotated tag |
| Tests in `release.yml` | One composite action for the steps of one OS, used by `platforms.yml` and `release.yml`; the OS table stays in `xtask platforms` | `platforms.yml` as a reusable workflow: it would branch on its caller for commit statuses, caching and label cancelling, and a dry run on a pull request would share the concurrency group of a label run on the same pull request |
| Where the release decisions live (version, pre-release, notes) | xtask commands with tests (§5.6) | Shell in the workflow: not testable, and CE-08R.2/.4 need tests with `// AC:` |
| The commit in `--version` | The crate `theos-build` with the git command line, a build-dependency whose `emit_commit` the binaries' `build.rs` calls (§5.9) | vergen-gitcl: stale in a worktree (P05 §4.3). Only `GITHUB_SHA` from CI: a local build never knows its commit |
| The check action | A composite action with `gh release download` and a problem matcher (§5.10) | A JavaScript action: needs Node, a bundler and its dependencies in this repository. A Docker action: Linux runners only. A `--format github` output: P05 ruled for the matcher, which configures GitHub's own tool (P05 §4.4) |
| Proof of the matcher | A test that applies the matcher's patterns to real `theos check` output (§5.10) | Only a workflow run: annotations cannot be asserted from a test |

## 5. Design

### 5.1 Parts, and the tool or crate each one uses

| Part | Tool or crate | Why custom where custom |
|---|---|---|
| Next version, release PR, tag | release-plz 0.4.3 (`release-plz/action`, pinned by commit) | |
| Changelog section | git-cliff 2.14.2 with `cliff.toml` | |
| App token | `actions/create-github-app-token`, pinned by commit | |
| Builds | `cargo build --release --locked --target <triple>` | |
| Universal binary | `lipo -create` on the macOS runner | |
| Checksums | `sha256sum` (coreutils on the Linux runner) | |
| GitHub Release | `gh release create` | |
| Per-OS tests | `.github/actions/os-checks`, `cargo xtask gate --only <checks>` | |
| The OS table | `xtask platforms` (`xtask/src/platforms.rs`), one new entry and one flag | |
| Version, pre-release flag, crate versions | xtask; `cargo_metadata` (in the workspace) for the crates, `semver` (re-exported by `cargo_metadata`) for the version | The decisions need tests; there is no tool that checks a tag against a workspace |
| Notes | xtask; `pulldown-cmark` (in the workspace) finds the section in `CHANGELOG.md` | Assembling three parts is a few lines |
| Workflow tests | `yaml-rust2` (in the workspace, used by xtask) | |
| Commit in `--version` | build script calling the git command line (G6) | vergen-gitcl reports a stale commit in a worktree (P05 §4.3) |
| `--version` output | clap `long_version` | |
| The check action | composite action, `gh` (preinstalled on GitHub's runners), GitHub problem matchers | |
| Matcher test | `regex` (in the workspace) on the matcher's patterns | |

### 5.2 release-plz (gate PR)

`release-plz.toml` (keys as probed in §4.3, checked against 0.4.3 when built):

```toml
[workspace]
git_only = true                     # versions from git tags; nothing to crates.io
release_always = false              # release only when a release PR is merged
features_always_increment_minor = true
dependencies_update = false
semver_check = false
changelog_update = false            # git-cliff writes CHANGELOG.md (§5.3)
git_release_enable = false          # release.yml creates the GitHub Release
git_tag_enable = false
git_tag_name = "v{{ version }}"     # every package reads the v* tags
pr_name = "chore(release): v{{ version }}"   # also the message of release-plz's commit
pr_branch_prefix = "release-plz-"
pr_body = """…"""                  # the six sections of the PR template (§5.7)

[[package]]
name = "theos-editor"               # the one package that creates the tag
git_tag_enable = true

[[package]]
name = "xtask"
release = false
```

`.github/workflows/release-plz.yml` runs on every push to `main`:

- **`release`**, first: `release-plz release`. With `release_always = false` it does nothing
  unless the push is the merge of a release PR. Then it creates the annotated tag `vX.Y.Z` with
  the App's token, and the tag starts `release.yml`.
- **`release-pr`**, after `release`: `release-plz release-pr` opens or updates the one release
  PR. Then the changelog step of §5.3 writes the section on the PR's branch.
- The App token comes from `actions/create-github-app-token` with the secrets
  `RELEASE_APP_ID` and `RELEASE_APP_PRIVATE_KEY`. The token never reaches a step that runs code
  from the repository beyond release-plz, git-cliff and git.
- Concurrency: `release-pr` and the changelog step share the group `release-plz-pr`, without
  cancelling, so two pushes never write the PR at once. `release` has no group. GitHub keeps only
  one pending run per group and replaces it, so a shared group could drop the run of a release
  PR's merge behind a later push, and that merge would never be tagged. Tagging is idempotent:
  release-plz skips a tag that exists.
- The workflow's own token has `contents: read`; the App's token does the writing.

The release PR touches `CHANGELOG.md`, a protected path, so `approval` keeps it waiting for Jann
(`docs/gate.md` §5). Claude never merges it.

### 5.3 The changelog (gate PR)

- `cliff.toml` groups commits as `docs/release.md` §4 says: Breaking changes, Features, Fixes,
  Performance, Documentation, Reverts. It drops `refactor`, `test`, `build`, `ci` and `chore`,
  and commits whose header does not parse. Each entry links to its pull request: the squash
  commit's title ends in `(#N)`. The tag pattern is `v[0-9]*`, so `-rc.N` tags count as releases
  and the next section starts after them.
- A composite action `.github/actions/changelog` installs the pinned git-cliff and writes the
  section of a given version. It takes `CHANGELOG.md` as it is on `main`, and prepends the
  section `git cliff --unreleased --tag v<version>` produces. The same `CHANGELOG.md` from `main`
  and the same history always give the same file, so running it on every update of the release
  PR is safe.
- In `release-plz.yml`, after `release-pr`: check out the release PR's branch (from the action's
  `pr` output) with the App token, run the changelog action for the workspace version on that
  branch, and commit and push `CHANGELOG.md` when it changed. The commit message is
  `chore(release): changelog of vX.Y.Z` (§5.7).
- The changelog commit's author and committer are the App's bot identity
  (`<user id>+<app slug>[bot]@users.noreply.github.com`, name `<app slug>[bot]`). release-plz
  0.4.3 updates an open release PR in place only when every commit after its own has an author
  whose login ends in `[bot]`. Otherwise it closes the PR and opens a new one
  (`release_pr/mod.rs`, `handle_opened_pr`).
- `release-plz.yml` also runs the changelog step on `pull_request` events (`synchronize`) of
  `release-plz-*` branches. When Jann changes the version in the release PR, the section follows
  his version before he merges. The step commits only when the file changed, so its own push
  ends the loop.
- Jann may edit the release PR: the version, or the section. A commit of his is not a bot's, so
  the next push to `main` closes the PR and opens a new one from `main` with release-plz's
  version and a regenerated section. `docs/release.md` says so: edit just before merging.
- `CHANGELOG.md` is added by the gate PR with its header only.

### 5.4 `release.yml` (gate PR)

Triggers:
- `push` of tags `v*`: the release;
- `pull_request` of type `labeled` with the label `release`: the dry run on a pull request.
  Claude adds the label once to the gate PR when its review loop is done, and to a later PR that
  changes the pipeline (`release.yml`, `release-plz.yml`, `.github/actions/os-checks/**`,
  `.github/actions/changelog/**`, `xtask/src/release/**`, `release-plz.toml`, `cliff.toml`).
  Like `windows` and `macos`, it is a deliberate request, never a run per push (§5.13);
- `workflow_dispatch`: the dry run on demand, also when started at a tag. Only a `push` of a tag
  publishes.

`concurrency: release-${{ github.event.pull_request.number || github.ref }}-${{ github.event.label.name }}`,
cancelling only on pull requests.

Jobs:

1. **`plan`** (Linux). `cargo xtask release plan` (§5.6) reads the event: on a tag it checks
   that the tag is `v` plus every crate's version and fails otherwise. It writes `version`,
   `prerelease`, `publish` (true only on a tag) and the test matrix from
   `xtask platforms --all` to the step outputs. On a tag it also runs `release notes` once, so a
   missing section fails before any test runs. On a dry run the version is the one
   `release-plz update` would propose. The job runs `release-plz update` in its checkout and
   reads the workspace version after it.
2. **`test`** (matrix from `plan`, `fail-fast: false`): Windows, Linux, macOS on Apple silicon,
   macOS on Intel, each running `.github/actions/os-checks` with its entry's checks and with
   every check forced to run (§5.5). No job saves a build cache. `windows` and `macos` restore
   the cache the `platforms` schedule saved; `linux` restores `ci`'s `test` cache; `macos-intel`
   has no saved cache and builds cold.
3. **`build`** (needs `test`), matrix:
   - Windows `x86_64-pc-windows-msvc`;
   - Linux `x86_64-unknown-linux-gnu`;
   - macOS: both Apple targets on one runner, merged with `lipo -create` into
     `universal-apple-darwin`, then ad-hoc signed with `codesign -s -` (`docs/release.md` §7).

   Each job runs `cargo build --release --locked -p theos -p theos-mcp --target …` and packs the
   archives of `docs/release.md` §3: `theos-<version>-<target>.zip` for Windows, `.tar.gz` for
   the others. It uploads them as workflow artifacts. The archive names carry the version of the
   build's checkout, which the binaries print. On a tag that is the release's version. On a dry
   run it is the checked-out version, while the notes show the section of the version
   `release-plz update` proposes. The two differ there, and that is accepted.
4. **`assemble`** (needs `build`, Linux). Downloads the archives, writes `SHA256SUMS` with
   `sha256sum`, and runs `cargo xtask release notes` (§5.6) to write `notes.md`. On a dry run it
   runs the changelog action first. It uploads all of them as the workflow artifact `release-<version>` (7 days on a
   dry run, 90 on a tag).
5. **`publish`** (needs `assemble`, only when `plan` says `publish`, `contents: write`):
   `gh release create v<version> --verify-tag --title v<version> --notes-file notes.md`,
   `--prerelease` when `plan` says so, with the archives and `SHA256SUMS`. When the release
   exists already (a re-run after `publish` failed half-way), it runs
   `gh release upload --clobber` with the files and `gh release edit` with the notes and the
   pre-release flag instead.

A failed job before `publish` creates no release (CE-08R.6). A failed run is re-run on the same
tag (`docs/release.md` §6). On a tag, `assemble` reads the section from the tagged
`CHANGELOG.md`, which the release PR wrote. On a dry run, it reads the section that the
changelog action writes in its checkout.

### 5.5 One OS table, one per-OS action (gate PR)

Erratum (P56): `release.yml`'s `test` job no longer runs `.github/actions/os-checks`, which P56
removed; it calls the reusable workflow `os-checks.yml` once per entry (`every: true`,
`status: false`), the jobs `platforms.yml` runs (`docs/gate.md` §1).

- `xtask/src/platforms.rs` gains the entry `linux` (`ubuntu-latest`; checks
  `test,slow-tests,ui`; Playwright's browsers in `~/.cache/ms-playwright`). No `platforms` run
  selects it: the schedule names `windows` and `macos`, a manual run has no `linux` input, and a
  label only `windows` or `macos`. Linux is tested by `ci` on every pull request.
- `cargo xtask platforms --all` prints every entry, for `release.yml`. The selection of
  `platforms.yml` is unchanged.
- The release runs each entry's checks as they are, so a release runs on every OS what
  `platforms` runs there, plus the Linux tests. "The full test suite" of CE-08R.6 is `test` and
  `slow-tests` on every OS, and `ui` where the table has it.
- `.github/actions/os-checks` holds the steps that the `platform` job of `platforms.yml` runs
  between checkout and the end: setup with the cache key, `xtask needs ui`, the UI setup,
  `cargo xtask gate --only <checks>`. Its inputs are the entry's fields, the cache key,
  `save-cache` and `every-check`. `platforms.yml` keeps the commit statuses and the concurrency
  of its label runs.
- A composite action cannot read `matrix`, and its inputs are strings. Every boolean input is
  compared with `== 'true'`, so `ui: false` on `macos-intel` stays false.
- On Linux the setup gets the GUI packages for the entry's checks (the setup action's
  `gui-packages`, as `ci.yml` does), and the UI action gets `browser-deps: true`, as `ci.yml`'s
  `ui` job does.
- **Every check runs on a release.** Under a `pull_request` event, `cargo xtask gate` narrows
  the checks by the changed paths (`xtask/src/scope.rs`), so `slow-tests` and `ui` would report
  "not needed" on a dry run that changes no code. `every-check: true` makes the gate run every
  check it is given, as label runs already do. The gate PR adds this as a flag of `gate`
  (`--every`) with a test, and `release.yml` always sets it.
- **`ac-trace` on a tag.** A tag checkout leaves `HEAD` detached, and `ac-trace` without a phase
  fails on a detached `HEAD` (`xtask/src/checks/ac_trace/mod.rs`). On a run whose ref is a tag
  (`GITHUB_REF` `refs/tags/…`), `ac-trace` checks the tags without a phase, as on a `gate/`
  branch. The gate PR adds this with a test. The dry run cannot reach this path, so the test is
  its only proof before the first tag.

### 5.6 xtask commands (gate PR)

Under `xtask/src/release/`, one module per command, registered as `cargo xtask release <cmd>`:

- **`release plan`**: from the GitHub event, or `--tag <name>` locally:
  - on a tag: parses it as `v` plus a SemVer version, fails unless every package of
    `cargo metadata` except `xtask` has that version (CE-08R.2), and sets `publish=true`;
  - otherwise the dry-run version is the workspace version, with `publish=false`;
  - `prerelease=true` exactly when the version has a pre-release part. That part must be `rc.N`;
    any other pre-release part fails (CE-08R.4);
  - writes `version`, `prerelease`, `publish` and `matrix` (from `platforms --all`) to the step
    outputs, and the same as JSON to stdout.
- **`release notes --version <v> --run-url <url> --commit <sha>`**: writes the notes to stdout:
  - the `CHANGELOG.md` section of `v` (found with `pulldown-cmark`: the level-2 heading that
    names the version, up to the next level-2 heading), and fails when there is none;
  - the macOS first-start steps of `docs/release.md` §7, kept as one constant in the module;
  - one line naming the run and the full commit hash with links.

The configuration tests live next to these modules and read the real files of the repository:

| Test | Proves |
|---|---|
| `release-plz.toml` has `git_only`, `release_always = false`, `changelog_update = false`, the workspace tag pattern, exactly one package with `git_tag_enable = true`, `xtask` with `release = false` | CE-08R.1, CE-08R.2 |
| Every workspace package except `xtask` inherits `version.workspace = true`, and `[workspace.package]` has `publish = false` | CE-08R.2 |
| `release-plz.yml` runs on pushes to `main`, runs `release` before `release-pr`, and uses the App token | CE-08R.1, CE-08R.2 |
| `cliff.toml` keeps exactly the commit types of `CONTRIBUTING.md` §2 that have a changelog group, and its tag pattern matches `v0.1.0-rc.1` and `v1.2.3` | CE-08R.1 |
| `release.yml`: `build` needs `test`, `assemble` needs `build`, `publish` needs `assemble` and runs only when `plan` says `publish`; the test matrix comes from `plan`; every build runs with `--locked`; the archive names follow `docs/release.md` §3 | CE-08R.3, CE-08R.6 |
| `platforms --all` lists `windows`, `macos`, `macos-intel` and `linux`, and every entry's checks include `test` and `slow-tests` | CE-08R.6 |
| `release plan` on `v0.1.0-rc.1` gives `prerelease=true`; on `v0.1.0` false; `v0.1.0-beta.1` and a tag that differs from the workspace version fail | CE-08R.2, CE-08R.4 |
| `release notes` gives the section of the version, the macOS steps, and the run and commit lines; a missing section fails | CE-08R.3 |
| The pins of release-plz and git-cliff are the same in every workflow and action that installs them | — |
| `gate --every` runs every given check under a `pull_request` event; `ac-trace` on a tag ref passes without a phase | CE-08R.6 |

**The workflow tests of P50** (`xtask/tests/workflows.rs`) keep holding, and none is weakened:

- the tests of the `platform` job (`platform_work_steps`, `step_kind`) follow its steps into
  `.github/actions/os-checks`, and `step_kind` learns the two new local actions;
- `EXPECTED_PLATFORMS` and `the_platform_table_is_windows_macos_and_intel` take the `linux` entry
  and assert that no `platforms` selection includes it;
- `release.yml` and `release-plz.yml` join `ALL_WORKFLOWS`. Each invariant over it gets at most
  one named exception, each with a test that it is the only one:
  - `token_reaches_only_the_steps_that_call_github`: the App token reaches the release-plz step,
    the changelog push and `gh release`;
  - `only_the_approval_checkouts_keep_the_git_credentials`: the checkout of the release PR's
    branch in `release-plz.yml` keeps the App's credentials, to push the changelog commit;
  - `no_step_condition_except_the_cache_ones`: `publish` runs only when `plan` says so, and the
    re-run branch of `publish` (§5.4).

### 5.7 The release PR passes the gate (gate PR)

The release PR's branch is `release-plz-*` and its title `chore(release): vX.Y.Z`, which
`branch.rs` and `pr-title` already know. The gate PR makes the remaining checks accept it:

- **`commit-msg`**: no change. release-plz commits with `pr_name` as its message
  (`chore(release): vX.Y.Z`), and the changelog commit is `chore(release): changelog of vX.Y.Z`.
  The check asks `Refs:` and `Phase:` only of phase branches (`xtask/src/conventional.rs`). A
  test runs both messages through the check on a `release-plz-*` branch.
- **`pr-body`**: configured, not relaxed (engineering directive 2). release-plz's `pr_body`
  template writes the six sections of `.github/pull_request_template.md`: Phase ("release
  vX.Y.Z"), Acceptance criteria and Final review ("none: a release PR"), Rulings ("none"), Gate
  ("the checks of this PR"), Protected paths (`CHANGELOG.md`), then the version and the
  changelog. A test renders the template's text against the check. Only if the check still
  rejects it does the gate PR add one narrow rule for `release-plz-*` branches with a release
  title, with a test.
- **`approval`**: unchanged. `CHANGELOG.md` is protected, so the release PR waits for `approved`.

Nothing is relaxed for other branches.

### 5.8 The tag ruleset (gate PR)

A new ruleset `gate/ruleset-tag-creation.json` (name `tag-creation`, `v*` tags) has the rule
`creation` and one bypass actor: the App (`actor_type: Integration`, `actor_id: <the App's id>`,
`bypass_mode: always`). `gate/ruleset-tags.json` keeps `update` and `deletion` and no bypass
actor, because a bypass actor bypasses every rule of its ruleset. So only the App creates `v*`
tags, and nobody moves or deletes one. The App's id comes from Jann (§8). `cargo xtask github check` compares the live
ruleset with the file. `cargo xtask github apply` makes them equal, and only Jann runs it.

### 5.9 `--version` (build PR)

- `theos-studio` gets a module `build_info` with one public function that returns
  `BuildInfo { version, commit, schema_version, generator_protocol }` and a `Display` that both
  binaries print:

  ```text
  theos 0.1.0-rc.1
  commit 3f2a9c1e0b7d4c8f9a6e5d4c3b2a1f0e9d8c7b6a
  schema_version 1
  generator protocol 1
  ```

  The first line names the binary (`theos` or `theos-mcp`). `-V` keeps clap's one line;
  `--version` prints all four (clap's `long_version`).
- `version` is `CARGO_PKG_VERSION`; `schema_version` is `theos_content::SCHEMA_VERSION`.
- The generator protocol has no constant today (`docs/generators.md` names protocol 1).
  `theos-studio` gets `GENERATOR_PROTOCOL: u32 = 1`, the editor's side of the protocol that P09's
  generator layer uses.
- The commit comes from a build script of each binary, not of `theos-studio`. A build script
  that reruns on every commit rebuilds its crate and every crate above it, and `theos-studio` sits
  below `theos-editor`; the binaries are leaves. `BuildInfo` takes the commit as an argument:
  `theos_studio::build_info(env!("THEOS_COMMIT"))`.
- The crate `theos-build` (G4: a lib, a build-dependency of the binaries only, no dependencies)
  holds the logic in `theos_build::emit_commit()`. The `build.rs` of `theos` and `theos-mcp` (and
  later P18's of `theos-editor`) is one call, `fn main() { theos_build::emit_commit(); }`: no
  second copy, and no `include!`, which the gate's `lints` check forbids in build scripts. The
  script:
  - honours a set `THEOS_COMMIT` from the environment first, so a packager can name the commit;
  - runs `git rev-parse HEAD` in the crate's folder and sets `THEOS_COMMIT`;
  - prints `cargo:rerun-if-changed` for the paths `git rev-parse --git-path HEAD` and
    `--git-path packed-refs` give, and on an attached `HEAD` also for its ref
    (`git symbolic-ref -q HEAD`, then `--git-path <ref>`). A detached `HEAD`, as on every tag
    build, needs only `HEAD`. `--git-path` answers relative to the folder git ran in, so the
    script joins the answer to that folder. These are the files of this worktree (P05's stale
    commit came from watching the main checkout's `HEAD`);
  - sets `unknown` when git is missing or the folder is not a repository (a build from an
    archive), and never fails the build.

  `release.yml` leaves `THEOS_COMMIT` unset: its checkouts are repositories.

### 5.10 The check action (build PR)

`actions/theos-check/action.yml`, a composite action:

- **Inputs:** `token` (optional, default the caller's workflow token: the repository is public),
  `project` (default `.`), `args` (extra arguments for `theos check`, split at spaces, default
  empty).
- **Version:** the ref it is used at, and the repository it comes from. `github.action_ref` and
  `github.action_repository` are unreliable inside composite actions (runner issues report them
  empty or the caller's). The first step therefore parses `$GITHUB_ACTION_PATH`
  (`…/_actions/<owner>/<repo>/<ref>/actions/theos-check`) first and reads the contexts only when
  the path has no `_actions/` form (a local `uses: ./actions/theos-check`). The ref must be a
  release tag, `vX.Y.Z` or `vX.Y.Z-rc.N`. Any other ref, or neither source, fails with exit 2 and
  a message that says to use the action at a release tag of `FPGSchiba/theos-editor`.
- **Steps:**
  1. Pick the archive for `runner.os`: Windows → `x86_64-pc-windows-msvc.zip`, Linux on X64 →
     `x86_64-unknown-linux-gnu.tar.gz`, macOS → `universal-apple-darwin.tar.gz`. Any other OS or
     architecture fails with a message.
  2. `gh release download <tag> -R <repo> -p <archive> -p SHA256SUMS` into `$RUNNER_TEMP`, with
     `GH_TOKEN` set to the input `token`.
  3. Check the archive against its own line of `SHA256SUMS`, picked by name (`sha256sum -c` on
     Linux and Windows' Git Bash, `shasum -a 256 -c` on macOS), then unpack it.
  4. `::add-matcher::$GITHUB_ACTION_PATH/theos-check.json`, run `theos check <project> <args>`
     in bash and keep its exit code (`code=0; theos check … || code=$?`, because the step runs
     with `bash -e`), then `::remove-matcher::` for both owners, and exit with that code: 0
     passes, 1 fails the job on findings, 2 fails on a usage or project error. A missing release
     or a failed download or checksum fails the step with the tool's own code.
- **`actions/theos-check/theos-check.json`:** two matchers, both with owner names, for the two
  line forms that P05 §5.4 fixes:
  - `^([^:]+):(\d+):(\d+): (error|warning) ([^:\s]+): (.*)$` → file, line, column, severity,
    code, message;
  - `^([^:]+): (error|warning) ([^:\s]+): (.*)$` → file, severity, code, message.

  The file group excludes `:`, so a line with a position matches only the first matcher. A path
  with a colon (possible on Linux and macOS only) gets no annotation; the line still shows in the
  log. The patterns use only constructs that JavaScript and the `regex` crate read the same way.
  Paths are project-relative, so annotations land on the right file only when the project is the
  repository's root. tower-of-theos's is. The README says so.
- **`actions/theos-check/README.md`:** use, inputs, the token, and the one step for Jann.
- **Tests** (CE-17.3), in `crates/theos/tests/`:
  - run the built `theos check` on a fixture project with an error with a position, a warning
    without one and a clean record. Every finding line must match exactly one matcher, whose
    groups give the finding's path, line, column, severity, rule and message. No other line of
    stdout matches;
  - parse `action.yml` with `yaml-rust2`: the archive names follow `docs/release.md` §3, the
    matcher file named in the steps exists, and the steps check `SHA256SUMS` before unpacking.
- The proof end to end comes after the first release: Jann adds the job to tower-of-theos (§8)
  and a commit with a finding shows the annotation.

### 5.11 The first version (build PR)

The build PR sets `[workspace.package] version = "0.1.0-rc.1"`. The first release PR after the
merge proposes `v0.1.0-rc.1` as release-plz's initial release (§4.3). It holds the changelog of
every commit until then. Jann reviews and merges it, or edits it. That version is milestone 0.1.0
of `CONTRIBUTING.md` §5 as a release candidate, since slice S2 is done with P49.

### 5.12 Documentation (gate PR)

- `docs/release.md`: §2 with the git-cliff step and `release_always`; §4 with the configuration as
  built in place of the sketch; §6 with "a commit of Jann's on the release PR makes the next push
  to `main` reopen it from `main`: edit just before merging"; the dry run and its label.
- `docs/gate.md`: the workflows `release-plz.yml` and `release.yml` with their triggers and what
  they cost; the label `release`; `gate --every`; `ac-trace` on a tag; the release PR's body; the
  tag ruleset's creation rule.
- `gate/repo-settings.toml`: the label `release` ("Run the release workflow's dry run on this
  pull request").
- `CONTRIBUTING.md` §5: tags are created by the App through the release pipeline.

### 5.13 CI minutes

- `release-plz.yml`: one short Linux job per push to `main`. It needs no build: release-plz
  reads `cargo metadata` and git. Its pushes cost more than the job: release-plz rebuilds the
  release PR's branch and the changelog job pushes a commit, so every push to `main` re-runs the
  release PR's `ci`, `pr` and `approval`, up to twice; `ci`'s concurrency cancels the first run,
  but its minutes are billed.
- `release.yml`: on the label `release`, on demand, and on a tag; never on a push to a pull
  request. A dry run costs one test run on four OSes, Intel macOS included (a macOS minute costs
  about ten Linux minutes), plus three build jobs. Claude labels the gate PR once, after its
  review loop. Only when that run fails does Claude push a fix and start a new label run, by
  removing and adding `release` (a label Claude may set, unlike `approved` and `needs-jann`).
- No other workflow changes its triggers. `platforms.yml` runs the same jobs through the shared
  action.

### 5.14 How each AC is proven

| AC | Tests (`// AC:`) | Run proof |
|---|---|---|
| CE-17.3 | the matcher test and the action test (§5.10) | after the first release, in tower-of-theos |
| CE-08R.1 | release-plz, cliff and workflow tests (§5.6) | the release PR that appears after the gate PR's merge, with the section |
| CE-08R.2 | release-plz config, workspace versions, `release plan` (§5.6) | `v0.1.0-rc.1` |
| CE-08R.3 | `release.yml` and `release notes` tests (§5.6) | the dry run's artifact `release-<version>` |
| CE-08R.6 | `release.yml` and `platforms --all` tests (§5.6) | the dry run's `test` jobs |
| CE-08R.4 | `release plan` tests (§5.6) | `v0.1.0-rc.1` is a pre-release |
| CE-08R.5 | `theos --version` and `theos-mcp --version` tests; `build_info` unit tests (§5.9) | the released binaries |

The gate PR carries the tests of CE-08R.1–08R.4 and 08R.6. The build PR carries CE-17.3 and
CE-08R.5. `cargo xtask ac-trace --phase P49` on the build PR shows all seven.

## 6. Interfaces other phases use

| Phase | What it uses |
|---|---|
| P18 | `release.yml`'s jobs: it adds the installer builds to `build` and their files to `assemble`. `build_info` for the About page, and `theos-editor`'s `build.rs` calls `theos_build::emit_commit()`. |
| P09 | `theos_studio::GENERATOR_PROTOCOL`. |
| Every phase | Squash titles end in `(#N)` and become changelog lines. `CONTRIBUTING.md` §3 already says to write them for release notes. |
| tower-of-theos | `FPGSchiba/theos-editor/actions/theos-check@vX.Y.Z` with `token`. |

## 7. Risks

- **A UI-only period opens no release PR.** release-plz opens one only when a crate's files
  changed (§4.3). If `main` has only `editor-ui/` changes since the last tag, there is no release
  PR. The next crate change opens one with every commit in its section, since git-cliff reads them
  all. Rare: UI features usually touch `theos-editor`'s commands.
- **Pre-release to final.** From `0.1.0-rc.1`, release-plz proposes the next version from the
  commits, not `0.1.0`. Jann sets the final version in the release PR (`docs/release.md` §2,
  item 1).
- **release-plz rewrites the PR on every push to `main`.** A commit of Jann's on the release PR
  makes the next push close it and open a new one from `main` (§5.3). `docs/release.md` says:
  edit just before merging.
- **The App's token** writes to the repository. It is used only in `release-plz.yml`, by
  release-plz, git-cliff and git, never by a build or test step.
- **Linux binary's glibc.** `ubuntu-latest` links against its glibc. tower-of-theos's CI runs on
  `ubuntu-latest` too. An older distribution may need a build on an older image later.
- **Dry runs cost macOS minutes.** Each label run tests on four OSes, Intel macOS cold. It runs
  only on the label, once per gate PR unless it fails.
- **The tag path differs from the dry run.** A tag checkout is detached and the event is `push`.
  `ac-trace`'s tag case (§5.5), `publish` and its re-run branch first run on Jann's
  `v0.1.0-rc.1`; their tests are the proof before it.
- **GitHub's matcher regex is JavaScript.** The test runs the patterns with the `regex` crate.
  The patterns avoid every construct where the two differ.

## 8. Needs Jann

Before the gate PR can merge:
- Create a GitHub App for release-plz with repository permissions contents write and pull
  requests write. Install it on this repository only. Store its id and private key as the
  secrets `RELEASE_APP_ID` and `RELEASE_APP_PRIVATE_KEY`.
- Give Claude the App's id (not a secret) for the bypass actor of `gate/ruleset-tag-creation.json`
  (§5.8). After the merge, run `cargo xtask github apply`.

After the first release (`v0.1.0-rc.1`, Jann's):
- Allow access to this repository's actions from his other private repositories (Settings ›
  Actions › General › Access).
- Add a read-only token for this repository's releases as a tower-of-theos secret, for example
  `THEOS_EDITOR_TOKEN`: a fine-grained token with contents read on `theos-editor` only.
- Add the job to tower-of-theos's workflow:
  `uses: FPGSchiba/theos-editor/actions/theos-check@v0.1.0-rc.1` with
  `token: ${{ secrets.THEOS_EDITOR_TOKEN }}`.

## 9. Review Focus — inputs most likely to break it

- A push to `main` that is not a release PR merge: `release` must create no tag.
- The first push after the gate PR, with no tag in the repository: no tag, and a release PR that
  proposes `0.0.0` until the build PR lands, then `0.1.0-rc.1`.
- Two pushes to `main` in quick succession: one release PR, one changelog commit on top. A
  release PR's merge followed at once by another push: the merge is still tagged.
- Jann changes the version in the release PR: the section follows; a push to `main` afterwards
  reopens the PR from `main`.
- The dry run under a `pull_request` event that changes no code: every check still runs.
- A commit that touches only `editor-ui/`, and one that touches only `docs/`: both in the section
  of their type, or dropped by type, never dropped by path.
- A squash title without `(#N)`, a revert, a breaking `!`, a header that does not parse.
- Tags `v0.1.0-rc.1`, `v0.1.0`, `v0.1.0-beta.1`, `v1.0`, and a tag whose version differs from
  `Cargo.toml`.
- One OS failing in `test`: no `build`, no release. A cancelled build: no release.
- A re-run of a failed `release.yml` on the same tag, after `publish` failed half-way: the
  release exists already.
- `CHANGELOG.md` without a section for the version; a section whose heading carries a date or a
  link.
- The check action at `main`, at a branch, at a tag without assets, with a wrong `SHA256SUMS`, on
  `ubuntu-24.04-arm`, on Windows' bash.
- `theos check` output with a colon in the message, a path with spaces or a colon, a path that
  is not UTF-8, notes and the summary on stderr.
- `--version` in a worktree after a commit and after a checkout of another branch; in a build
  from an archive without `.git`; with `THEOS_COMMIT` set.

## 10. Rulings (Claude's calls)

- Ruling: the changelog commit is a second commit on the release PR's branch, not an amend of
  release-plz's — release-plz reads its own PR by branch name, and amending its commit could
  look like a foreign change to it — cost if wrong: one more commit in the squashed release PR.
- Ruling: `release.yml` runs every entry's checks of the OS table, clippy and lints included, not
  only the tests — one definition of what an OS runs, and the extra checks take minutes next to
  the tests — cost if wrong: a few runner minutes per release.
- Ruling: `GENERATOR_PROTOCOL` lives in `theos-studio`, not in `theos-maps` — both binaries
  depend on `theos-studio` and neither on `theos-maps`, and the studio runs generators in P09 —
  cost if wrong: one constant moves.
- Ruling: the font licences that `theos-maps` needs in a release (status, P08) are not P49's —
  `theos` and `theos-mcp` do not embed `theos-maps` — cost if wrong: P09 adds them to
  `assemble` when a released binary embeds it.
- Ruling: the action supports Linux X64, Windows X64 and macOS, nothing else — the release has
  no other binaries — cost if wrong: a clear failure on an ARM Linux runner.
- Ruling: the dry run uses the version `release-plz update` would propose, not a made-up one —
  the dry run then proves the release-plz configuration too — cost if wrong: the dry run needs
  the full history, which every checkout of the gate fetches already.
- Ruling: the dry run on a pull request starts from the label `release`, not from every push that
  changes `release.yml` — the umbrella asks for a run on the gate PR, and CLAUDE.md keeps OS runs
  on pull requests behind labels because a macOS minute costs ten Linux minutes — cost if wrong:
  a pipeline change merges without a dry run when nobody labels it; §5.4 lists the paths that
  call for the label.
- Ruling: the commit's build script is one file in `theos-studio`'s folder, included by the
  binaries' `build.rs`, not `theos-studio`'s own build script (Jann chose the git command line
  in a build script on 29 Nov; where it runs is Claude's call) — a build script in
  `theos-studio` would rebuild it and `theos-editor` after every commit — cost if wrong: the
  `include!` path moves.
- Ruling: Jann's edits on the release PR are lost on the next push to `main`, and the docs say to
  edit just before merging — release-plz 0.4.3 reopens a PR that has a commit from a person, and
  changing that means forking its behaviour — cost if wrong: Jann redoes an edit once.

## 11. Left to the builder

- The exact keys of `cliff.toml`, checked against git-cliff 2.14.2, and the exact `pr_body`
  template against the `pr-body` check (§5.7).
- The commit pins of `release-plz/action`, `actions/create-github-app-token` and
  `actions/upload-artifact`/`download-artifact`.
- How `os-checks` is split from `platforms.yml` so that `platforms` behaves as before, under the
  test rules of §5.6.
