# Release pipeline

Status: accepted with the handoff; built in P49 (CE-08R) and extended in P18 (CE-49). Binding.
Versioning and tagging rules are in `CONTRIBUTING.md` §5.

## 1. Goals

- Jann decides when a release happens; nothing else does.
- One product version and one tag per release.
- The changelog is written from the Conventional Commits on `main`, not by hand.
- Every artifact is built by CI from the tagged commit with `--locked`, for Windows, Linux and
  macOS, with checksums, a link to the run that built it and a build provenance attestation
  (§3).
- Nothing is published unless the full test suite passed on all three platforms for that commit.

## 2. Flow

```text
push to main ──► release-plz updates the release PR "chore(release): vX.Y.Z"
                 (version in [workspace.package]), git-cliff adds the CHANGELOG.md section
Jann merges the release PR
             ──► release-plz creates the annotated tag vX.Y.Z on main
tag vX.Y.Z   ──► release.yml: tests on windows-latest, ubuntu-latest, macos-latest,
                                macos-15-intel
             ──► builds on all three (macOS: arm64 + x86_64, merged into universal binaries)
                 ──► GitHub Release vX.Y.Z with artifacts, SHA256SUMS,
                     notes = the CHANGELOG section and the run that built it
                     (pre-release for -rc.N)
```

1. **Release PR.** On every push to `main`, release-plz (`release-plz.yml`, job `release-pr`)
   opens or updates one pull request with the next version, from the commit types since the last
   tag. Then git-cliff writes the new `CHANGELOG.md` section in a second commit on the PR's
   branch. When a commit lands on that branch (Jann's, for example), the job `changelog` writes
   the section again, so it follows a version Jann changed. The job runs only for the release PR
   the App opened (a pull request opened by a bot); write access to the repository is the trust
   boundary, the condition only guards against accidents. A release whose commits are all of
   skipped types (refactor, test, build, ci, chore) gets the section `No user-facing changes.`
   The PR touches protected paths, so the gate keeps it waiting; Claude never merges it. Jann can
   change the proposed version (for example to reach a milestone or cut `-rc.1`) before merging:
   edit it in `Cargo.toml` `[workspace.package]`, let `Cargo.lock` follow (`cargo update -w`), and
   push both together. The
   PR body is written by release-plz (`pr_body`) with the sections of the PR template, so `pr-body`
   passes.
2. **Tag.** Merging the release PR makes release-plz (job `release`) create the tag `vX.Y.Z`.
   `release_always = false`, so it tags only the merge of a release PR and never an ordinary push.
   Only the `theos-editor` package creates a tag; all crates are in one version group. The tag is
   created with the token of the release App, so it starts `release.yml`.
3. **Build and publish.** The tag starts `release.yml`. It first runs the full test suite on
   Windows, Linux, macOS on Apple silicon and macOS on Intel (`macos-15-intel`), every check
   forced to run (`--every`): one call of `os-checks.yml` per OS, the jobs `platforms.yml` runs
   (`docs/gate.md` §1). Windows and macOS are not part of the per-PR gate, so this is
   where a break on one of them is caught before anything ships. Every job waits for the one
   before it. Then it builds and checksums the archives, attests them (build provenance, §3)
   and creates the GitHub Release. If any platform fails, no release is created; the fix goes
   to `main` and a new patch version is cut. Nothing is published to crates.io.
4. **Consumers.** tower-of-theos runs `theos check` through the check action of this repository
   (`actions/theos-check/`), used at a release tag, which selects the released binary; moving it
   to a new release is a normal pull request there.

### Dry run

The label `release` on a pull request and a manual run (`workflow_dispatch`) run `release.yml`
without `publish`. The version is the one release-plz proposes, and the changelog action writes
its section in the checkout. The archives, `SHA256SUMS` and the notes stay as the workflow
artifact `release-<version>` for 7 days. Any other label on the pull request starts a run that
skips at `plan`. The concurrency group of `release.yml` is
`release-${{ github.event.pull_request.number || github.ref }}-${{ github.event.label.name }}`,
so another label added to the pull request does not cancel a running dry run.

## 3. Artifacts

| Artifact | From | Built since |
|---|---|---|
| `theos-<version>-x86_64-pc-windows-msvc.zip` (`theos.exe`, `theos-mcp.exe`) | `cargo build --release --locked` | P49 |
| `theos-<version>-x86_64-unknown-linux-gnu.tar.gz` (`theos`, `theos-mcp`) | same | P49 |
| `theos-<version>-universal-apple-darwin.tar.gz` (`theos`, `theos-mcp`) | builds for `aarch64-apple-darwin` and `x86_64-apple-darwin`, merged with `lipo` | P49 |
| `Theos Editor_<version>_x64-setup.exe` | Tauri bundler (NSIS) | P18 |
| `Theos Editor_<version>_universal.dmg` | Tauri bundler, target `universal-apple-darwin` | P18 |
| `SHA256SUMS` | all files above | P49 |
| Build provenance attestation | `actions/attest` in `publish`, one attestation whose subjects are the files of `SHA256SUMS` | P49 |

Anyone can check that an archive was built by this repository's `release.yml` from the tagged
commit, with the GitHub CLI:

```text
gh attestation verify theos-<version>-x86_64-pc-windows-msvc.zip --repo FPGSchiba/theos-editor
```

`theos --version`, `theos-mcp --version` and the editor's About page show the product version, the
commit, the data model `schema_version` and the generator protocol version.

## 4. Configuration

`release-plz.toml` (release-plz 0.4.3, pinned in `gate/tools.toml` `[release]`):

- `git_only = true`: versions come from the `v*` tags; no registry is read.
- `release_always = false`: a tag only when a release PR is merged.
- `features_always_increment_minor = true`: a `feat` raises the minor version, also before 1.0.
- `changelog_update = false`: git-cliff writes `CHANGELOG.md`. Only `theos-editor` sets
  `changelog_update = true` (with `changelog_config = "cliff.toml"`): release-plz opens a release
  PR only when it changes a file, and before the first tag the version does not change. The
  section it writes is replaced by git-cliff's on the PR's branch.
- `git_release_enable = false`: `release.yml` creates the GitHub Release.
- `git_tag_enable = false`, `git_tag_name = "v{{ version }}"`; the package `theos-editor` sets
  `git_tag_enable = true`, so it alone creates the tag. `xtask` has `release = false`.
- `pr_name = "chore(release): v{{ version }}"`, `pr_branch_prefix = "release-plz-"`, and
  `pr_body`, which has the six sections of the PR template plus a Release section.

`cliff.toml` (git-cliff 2.14.2, pinned in `gate/tools.toml` `[release]`): groups commits into
Breaking changes, Features, Fixes, Performance, Documentation and Reverts, drops `refactor`,
`test`, `build`, `ci` and `chore`, drops commits that are not Conventional Commits, and links
each entry to its pull request. A `-rc.N` tag ends a section like any other tag. The action
`.github/actions/changelog` prepends `git cliff --unreleased --tag v<version>` to the
`CHANGELOG.md` of `main`.

Workflows:

| Workflow | Triggers | Jobs |
|---|---|---|
| `release-plz.yml` | push to `main`; push to the branch of a release PR (`release-plz-*`) | `release` (tag), `release-pr`, `changelog` |
| `release.yml` | tag `v*`; label `release`; `workflow_dispatch` | `plan`, `test` (one call of `os-checks.yml` per OS), `build`, `assemble`, `publish` |

The release App's token does every write of `release-plz.yml`; the workflows' own token only reads.
The tag ruleset lets only the App create `v*` tags (`docs/gate.md` §6).

## 5. Branches and hotfixes

Before 1.0 there are no release branches: every release is cut from `main`, and fixes go to
`main` first. After 1.0, a `release/vX.Y` branch may be created for patch releases of an older
minor version; that decision is Jann's.

## 6. When something goes wrong

- A failed `release.yml` run is re-run on the same tag; the tag never moves.
- The PR jobs of `release-plz.yml` (`release-pr` and `changelog`) share one concurrency group, and
  GitHub keeps only one pending run per group. A changelog run can therefore replace a queued
  release-PR update. The release PR catches up on the next push to `main`.
- A commit of Jann's on the release PR makes the next push to `main` close it and open a new one
  from `main`. Edit the version or the section just before merging.
- CI cost: `release-plz.yml` itself is one short Linux job, but every push to `main` also re-runs
  the release PR's full PR checks (`ci` with gate, test, coverage and ui, plus `pr` and
  `approval`). release-plz rebuilds the PR branch and the `changelog` job pushes a commit, so the
  checks run up to twice per push to `main`; `ci`'s concurrency cancels the first run, but its
  minutes are billed.
- A broken release is followed by a fixed patch release; its GitHub Release notes say which
  version replaces it. Tags and releases are never deleted.

## 7. macOS without signing

v1 ships macOS builds ad-hoc signed only, without an Apple Developer ID and without
notarization. Gatekeeper therefore blocks the downloaded app and binaries on first start. Every
GitHub Release contains these steps in its notes:

- App: right-click **Theos Editor** › **Open** once, or allow it under System Settings › Privacy
  & Security.
- CLI: `xattr -d com.apple.quarantine theos theos-mcp` after unpacking.

Signing and notarization need an Apple Developer account; adding them later changes only
`release.yml` and its secrets.

## 8. Not in v1

Code signing for Windows (the installer shows a SmartScreen warning until a certificate is
added), Developer ID signing and notarization for macOS (§7), the Tauri auto-updater (needs
signing keys), and crates.io publishing.