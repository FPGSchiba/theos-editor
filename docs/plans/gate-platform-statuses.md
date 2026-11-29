# Platform results as commit statuses — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** each OS job of `platforms` writes a commit status `platforms result / <os>` on the PR's
head commit, so both OS results stay visible whichever run the PR page shows.

**Architecture:** two steps in the matrix job `platform` (pending first, result last), the GitHub
CLI against the statuses API, job-level `statuses: write`; the workflow tests pin them.

**Tech Stack:** GitHub Actions, `gh api`, `yaml-rust2` in `xtask/tests/workflows.rs`.

**Spec:** `docs/superpowers/specs/2026-11-29-platform-statuses-design.md`

## Global Constraints

- Gate change, no phase: no ACs, no `Refs:`/`Phase:` footers. Commits: Conventional Commits,
  summary ≤ 72 characters ending ` (gate)`, footers
  `Claude-Session: 23efbf7f-aafa-4d3a-919c-53a365bd7d00` and
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- No `${{ }}` expression inside a `run:` script; values through `env`. `shell: bash`.
- Statuses only on `pull_request` events; head SHA (`github.event.pull_request.head.sha`).
- A cancelled or timed-out job writes `error` (`always()`, `cancelled` mapped to `error`); a newer
  run's `pending` comes after it, because the group's next job starts only when the old one ended.
- `statuses: write` on the `platform` job only; every other job keeps its current permissions.
- No check is weakened: existing workflow assertions stay; new ones are added.
- `cargo xtask gate` passes on Windows before the push.

## Review Focus

1. A newer label run cancels an older one for the same OS → the older one must not overwrite the
   newer `pending` (test: the last step's `if` contains `always()` and the script maps `cancelled` to `error`).
2. The status lands on the head commit, not the merge commit `github.sha` (test pins the SHA
   expression).
3. A schedule or manual run writes no status (test: both steps are conditioned on
   `pull_request`).
4. The permissions test still rejects job-level permissions everywhere else.
5. Windows runner: the steps run under bash (test: `shell: bash`).

---

### Task 1: The status steps, their permissions, tests and docs

**Files:**
- Modify: `.github/workflows/platforms.yml` (job `platform`: `permissions`, first and last step;
  header comment)
- Modify: `xtask/tests/workflows.rs` (permissions test; platform job step tests; any step-index
  constants shift by one)
- Modify: `docs/gate.md` §1, the "Windows and macOS" paragraph

- [ ] **Step 1: Tests first** in `xtask/tests/workflows.rs`:
  - permissions: `platforms.yml` job `platform` has exactly `contents: read`, `statuses: write`;
    the other jobs still none
  - `the_platform_job_writes_its_result_as_a_status` (or similar): the first step and the last
    step of `platform` run `gh api` against `statuses/$SHA` with context
    `platforms result / $NAME`; `env` maps `SHA` to `${{ github.event.pull_request.head.sha }}`,
    `NAME` to `${{ matrix.name }}`, `GH_TOKEN` to `${{ github.token }}`; first step
    `if: github.event_name == 'pull_request'`, state `pending`; last step
    `if: ${{ always() && github.event_name == 'pull_request' }}`, state from `job.status`
    (env `STATE: ${{ job.status }}`); both `shell: bash`; no `${{` in either `run:`
- [ ] **Step 2:** `cargo nextest run -p xtask --test workflows` → fail.
- [ ] **Step 3:** edit `platforms.yml`; update the header comment (why statuses) and
  `docs/gate.md`.
- [ ] **Step 4:** `cargo fmt`, `cargo clippy -p xtask --all-targets -- -D warnings`,
  `cargo nextest run -p xtask` → pass.
- [ ] **Step 5: Commit** `ci(gate): write each platform result as a commit status (gate)`.
