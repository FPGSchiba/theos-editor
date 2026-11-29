# Platform results as commit statuses — design

Gate change, no phase. Branch `gate/platform-statuses`, one PR ending `(gate)`; protected paths,
so it waits for Jann. Follows #75.

## Why

A PR labelled `windows` and `macos` still shows only one OS check after #75. Every label starts its
own `platforms` run, and the PR's checks box shows the jobs of only one run of a workflow per
commit. On PR #76 the API listed `windows` and `macos` both pending in runs 46260631647 and
46260631795; the PR page showed only `platforms / macos`. #75 removed the skipped entries, which
were not the cause. Any later label (`approved`, `needs-jann`) also starts a `platforms` run that
may become the one shown and hide both OS checks.

**Goal:** both OS results stay visible on the PR, whichever run GitHub shows, and a red result
cannot hide. **Non-goals:** changing which OS runs when, the matrix, or the cost of a run.

## Approaches (picked: 1)

1. **Each OS job writes a commit status (picked).** The PR shows the latest status of every
   context, independent of runs.
2. A dispatcher workflow starts `platforms` as `workflow_dispatch`: unknown whether such runs show
   on the PR; needs a spike.
3. One run tests every OS label on the PR: the second label restarts the first OS, any other label
   restarts both (Windows ≈ 60 min). Too dear.

## Design

In the matrix job `platform` of `.github/workflows/platforms.yml`, on `pull_request` events only:

- **First step** (before checkout): set the commit status of the PR's head commit
  (`github.event.pull_request.head.sha`, not the merge commit) with context
  `platforms result / <matrix.name>`, state `pending`, description `running`, and `target_url`
  the run (`<server_url>/<repository>/actions/runs/<run_id>`).
- **Last step**, `if: ${{ always() && github.event_name == 'pull_request' }}`: the same context
  with state `success` or `failure` from `job.status`; `cancelled` (also a timeout) becomes `error`
  in the script, so a killed job does not stay `pending`. This is safe with `cancel-in-progress`:
  the newer job of the same group starts only after the cancelled one has finished, so its
  `pending` comes after the old `error`.
- Tool: the GitHub CLI on the runner (`gh api --method POST repos/<repo>/statuses/<sha>`), token
  `github.token` through `env` (`GH_TOKEN`); values reach the script only through `env`, never
  through `${{ }}` inside `run:`. `shell: bash` (Windows' default is pwsh).
- **Permissions:** the `platform` job gets `contents: read` and `statuses: write` (a job-level
  block replaces the top-level `contents: read`). The workflow tests allow it for that job only.
- Schedule and manual runs write no status: they have no PR, and the weekly run is read in Actions.
- The statuses are not required checks; nothing else changes.

## Left to the builder

The exact step names and the assertions in `xtask/tests/workflows.rs` (pin: the two steps, their
conditions, the context, the head SHA, the `always()` rule and the `cancelled` to `error` mapping, the permissions of `platform`
only). `docs/gate.md` §1 (the Windows and macOS paragraph) says why the statuses exist.
