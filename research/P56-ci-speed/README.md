# CI speed research: every PR check under 15 minutes (Rust workspace, GitHub Actions)

Researched 1 Dec 2026. Every claim carries its source and the version or date it applies to.
**Unconfirmed** marks what I could not confirm from a primary source; **Inferred** marks my own
reasoning from confirmed facts.

---

## 1. cargo-llvm-cov: can coverage be sharded and merged?

**Confirmed facts**

- Latest cargo-llvm-cov is **0.9.2 (2026-11-20)**
  ([CHANGELOG](https://github.com/taiki-e/cargo-llvm-cov/blob/main/CHANGELOG.md)). The Unreleased
  section has "Fix an issue with nextest archive and Cargo 1.100's v2 build-dir layout". If you
  are on Cargo 1.100+ with the new build-dir layout, wait for the next release or pin carefully.
- **Merging runs is a documented feature.** You run each condition with `--no-report`, then
  generate one report ([README, 0.9.2](https://docs.rs/crate/cargo-llvm-cov/latest/source/README.md)):
  ```sh
  cargo llvm-cov clean --workspace
  cargo llvm-cov --no-report --features a
  cargo llvm-cov --no-report --features b
  cargo llvm-cov report --lcov
  ```
  The README documents this for **one machine and one target dir**. It does not document merging
  across machines.
- **Archive support:**
  - `cargo llvm-cov nextest --archive-file` arrived in 0.6.0 (2023-12-28).
  - `nextest-archive` gained `--release`/`--cargo-profile` in 0.6.6 and `--target` in 0.6.1.
  - `report --nextest-archive-file` arrived in 0.6.7 (2024-03-10)
    ([CHANGELOG](https://github.com/taiki-e/cargo-llvm-cov/blob/main/CHANGELOG.md)).
  - The maintainer's own example
    ([issue #265](https://github.com/taiki-e/cargo-llvm-cov/issues/265)):
    ```sh
    cargo llvm-cov nextest-archive --archive-file a.tar.zst
    cargo llvm-cov nextest --archive-file a.tar.zst --text --fail-under-lines 70
    ```
- **`show-env`** prints the environment cargo-llvm-cov uses for instrumented builds, so any
  command can produce coverage. `report` then merges whatever profiles exist. The README warns that
  "subcommands other than `report` and `clean` may not work correctly" under that environment
  ([README](https://docs.rs/crate/cargo-llvm-cov/latest/source/README.md)):
  ```sh
  source <(cargo llvm-cov show-env --sh)   # --pwsh/--cmd/--fish since 0.7.0
  cargo llvm-cov clean --workspace
  cargo build / cargo nextest ...           # instrumented
  cargo llvm-cov report --lcov
  ```
- **`--partition` with cargo-llvm-cov is officially unresolved.**
  [Issue #281 "nextest --partition integration"](https://github.com/taiki-e/cargo-llvm-cov/issues/281)
  (opened 2023-05-15) is still open on 2026-12-01. Each partition succeeds but yields only partial
  coverage, and no built-in "collect profraw, merge in a later job" flow exists. In
  [#265](https://github.com/taiki-e/cargo-llvm-cov/issues/265) one user found that copying only
  the `*.profraw` files to a clean environment made `report` fail with "no input files specified"
  from `llvm-profdata merge`. The maintainer pointed to `show-env` for complex nextest setups.
- **LLVM basics** ([rustc book, instrument-coverage](https://doc.rust-lang.org/rustc/instrument-coverage.html)):
  - `LLVM_PROFILE_FILE` accepts `%p` (pid), `%h` (host) and `%Nm` (binary signature).
  - `llvm-profdata merge -sparse *.profraw -o x.profdata` merges many raw profiles.
  - `llvm-cov` needs the **instrumented binaries** (`--object`) that produced them.
  - Raw data "may require exactly the LLVM version used by the compiler".
- `--remap-path-prefix` exists ("Use --remap-path-prefix for workspace root … not fully compatible
  with doctest") ([cli.rs 0.9.2](https://docs.rs/crate/cargo-llvm-cov/latest/source/src/cli.rs)).

**A sharded coverage flow that should work (Unconfirmed: no published end-to-end example found)**

1. **Build job (Linux):**
   - `source <(cargo llvm-cov show-env --sh)`, then `cargo llvm-cov clean --workspace`.
   - Run `cargo nextest archive --workspace --archive-file cov.tar.zst`. The instrumented
     binaries are built once.
   - Alternatively, run `cargo llvm-cov nextest-archive --archive-file cov.tar.zst`.
2. **N shard jobs:**
   - Check out the same commit at the same path. Linux runners always use
     `/home/runner/work/<repo>/<repo>`, so paths match.
   - Set the same `show-env` env, with `LLVM_PROFILE_FILE` pointing into the target dir and using
     `%p`/`%m`.
   - Run `cargo nextest run --archive-file cov.tar.zst --extract-to target --partition hash:k/N`.
     Extracting to the original `target` dir keeps the binary paths identical.
   - Upload `target/**/*.profraw`.
3. **Report job:**
   - Download the archive and every profraw into the same layout.
   - Run `cargo llvm-cov report --nextest-archive-file cov.tar.zst --lcov`. As a fallback, use
     `llvm-profdata merge` plus `llvm-cov export --object …` for each binary.
4. **Requirements and pitfalls:**
   - Every job needs the same toolchain (LLVM version) and the **same binaries**, which means the
     one archive.
   - The workspace path must be the same, or remapped.
   - Profraw names must be unique per process (`%p`/`%m`).
   - Doctests need `--doctests` and are unstable.
   - Branch coverage is unstable.
   - Build-script coverage changed in 0.9.0.
   - Clean before building, because stale profraw/profdata files skew results (0.6.9 skips the
     merge when only profdata exists).

**Cheaper alternatives that are documented**

- **Split by package:** run `cargo llvm-cov --no-report -p <group>` in several jobs and merge.
  This rebuilds shared dependencies in each job and has the same cross-machine merge question, so
  it is not better.
- **Make the coverage job cheaper instead of sharding it:** exclude the already-sharded slow tests
  from the coverage run with a nextest filterset (`-E 'not test(...)'`). Coverage then measures
  only the fast suite (Inferred).

---

## 2. cargo-nextest: archives and partitioning

**Archives** ([nexte.st, Archiving](https://nexte.st/docs/ci-features/archiving/), docs current Nov 2026):

- `cargo nextest archive --workspace --archive-file a.tar.zst`. Zstd tar is the only format. The
  archive keeps the build options.
- **Contents:** test binaries, linked dylibs, non-test binaries used by integration tests, build
  script `OUT_DIR`s (0.9.66+), and `cargo-metadata.json` / `binaries-metadata.json`. **Source is
  not included**, so check out the same revision.
- **Filtered archives:** `-E '<filterset>'` (0.9.109+).
- **Extra files:** `archive.include` in the profile config.
- **Run:** `cargo nextest run --archive-file a.tar.zst [--extract-to DIR] [--workspace-remap PATH]`.
  By default the source must be at the same path. Paths are remapped to the extracted target dir.
- **Target machine:** needs nextest (same version recommended). **Cargo and Rust are not needed**:
  `cargo-nextest nextest run …` works without them.
- **Relocatable tests:**
  - Read `CARGO_MANIFEST_DIR` at runtime (`std::env::var`), not with `env!`.
  - Find binaries via `NEXTEST_BIN_EXE_<name>`, or `CARGO_BIN_EXE_<name>` (0.9.130+).
- **Cross-OS:** the archive is for the OS/target it was built for. Cross-compilation is a
  documented use case (`--target` + `platform(target)` filters). **One archive per OS**, reused by
  every job of that OS: this is the intended pattern.
- **Windows notes** ([nexte.st Windows](https://nexte.st/docs/installation/windows/)):
  - Process creation is slow and nextest spawns one process per test, so it is slower than on
    Unix.
  - Put `CARGO_HOME`, the repo and the target dir on a **Dev Drive**, or add Defender exclusions
    for them.
  - Antivirus slows test runs "even with real-time monitoring disabled".
- **macOS notes** ([nexte.st macOS](https://nexte.st/docs/installation/macos/)):
  - XProtect can make runs "significantly slower"; a sign is simple tests taking more than 0.2 s.
  - The fix is the Developer Tools exception for the terminal. Whether that applies to GitHub
    macOS runners is **Unconfirmed**.

**Partitioning** ([nexte.st, Partitioning](https://nexte.st/docs/ci-features/partitioning/)):

- `slice:m/n` (since **0.9.127**):
  - Round-robin over all tests after filters.
  - Most even split; this is what the docs recommend over `count:`.
- `hash:m/n`:
  - Stable assignment by hash of the binary ID and test name.
  - Can be uneven for small sets.
- `count:m/n`: per binary and **deprecated**.
- **Combining:** works with `--archive-file`. Example (GitLab):
  `cargo nextest run --workspace --partition slice:${CI_NODE_INDEX}/${CI_NODE_TOTAL}`.
- **GitHub Actions example:** the official
  [nextest-rs/reuse-build-partition-example](https://github.com/nextest-rs/reuse-build-partition-example)
  workflow.
  - A build job runs `cargo nextest archive` and uploads the artifact.
  - A matrix job (`partition: [1, 2]`) downloads it and runs
    `cargo nextest run --archive-file … --partition …`.
  - The matrix job installs only nextest (no Rust) and checks out the source.
- **Uneven test times:** none of `slice`/`hash`/`count` is time-weighted. For a few very heavy
  tests, use explicit filtersets per job (`-E 'test(=heavy_a)'`) next to a `slice:` job for the
  rest. That is what the Linux setup already does.

---

## 3. GitHub Actions cache (late 2026), rust-cache, alternatives

**Limits and policy**

- **Default: 10 GB per repository, free on every plan**
  ([Limits](https://docs.github.com/en/actions/reference/limits);
  [Dependency caching](https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching)).
- **Can be raised since 2025-11-20**
  ([changelog](https://github.blog/changelog/2025-11-20-github-actions-cache-size-can-now-exceed-10-gb-per-repository/)):
  - Enterprise, organization and repository admins can set a size limit and a retention limit.
  - **Going above 10 GB "requires a valid Pro, Team, or Enterprise account".** A payment method
    must be on file
    ([caching docs](https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching)).
  - User-owned repositories can go **up to 10 TB**.
  - **Price: $0.07 per GiB-month above 10 GB**, measured by hourly peak, and charged only if the
    limit is set above 10 GB
    ([Actions billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions)).
  - None of these sources makes an exception for public repositories, so public repos pay the same
    way: **Unconfirmed** that any free raise exists. Example: a 20 GB limit costs about
    $0.70/month at most (Inferred).
  - When a budget is reached, the cache becomes read-only for the repos using higher limits.
- **Eviction:**
  - Entries not accessed for 7 days are removed.
  - Over the limit, entries are deleted by last access date, oldest first.
  - Enforcement moved from every 24 h to **every hour**
    ([changelog 2025-09-29](https://github.blog/changelog/2025-09-29-new-date-for-enforcement-of-cache-eviction-policy/)).
- **Scoping**
  ([caching docs](https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching)):
  - A run restores from its own ref or the default branch; PR runs can also read from the base
    branch.
  - **A PR's caches are saved under `refs/pull/N/merge` and cannot be used by main or by other
    PRs.**
  - Inferred: every PR that saves its own Linux caches adds GBs that no other run can reuse. This
    is the likely reason the cache is at 9.3 GB and the Windows/macOS caches get evicted.
- **Rate limits:** 200 uploads/min and 1,500 downloads/min per repository.
- **Windows:**
  - actions/cache archives with gzip and bsdtar on Windows, while Linux/macOS use zstd. Windows
    restores are slower as a result.
  - GNU tar with zstd was tried as the Windows default in actions/cache 3.2.1 and reverted in
    3.2.2. Cross-OS archives are opt-in (`enableCrossOsArchive`)
    ([actions/cache workarounds mirror](https://gitea.psi.ch/actions/cache/src/tag/v3.2.2/tips-and-workarounds.md)).
  - **Unconfirmed** whether this still holds in the v4/v5 action.

**Swatinem/rust-cache** (inputs as of v2.9.3; [README](https://github.com/Swatinem/rust-cache),
[CHANGELOG](https://github.com/Swatinem/rust-cache/blob/master/CHANGELOG.md)):

- **Caches:**
  - `~/.cargo`: bin, registry index/cache, git deps; `registry/src` is excluded.
  - `./target`: **dependency** artifacts only.
- **Cleans before saving:**
  - workspace crates;
  - incremental artifacts;
  - unused deps;
  - files older than one week;
  - pre-existing `~/.cargo/bin` files.
- **Sets `CARGO_INCREMENTAL=0` automatically.**
- **Size-relevant inputs:**
  - `save-if: ${{ github.ref == 'refs/heads/main' }}`: **save only from main**, so PRs only
    restore. This is the most important lever against the refs/pull/N/merge cache pile-up.
  - `shared-key`: one key across jobs, so jobs with identical builds can share one entry.
  - `cache-targets: false`: caches only `~/.cargo` (registry plus git); the target is not
    cached. The cache becomes tiny, but every dependency compiles again.
  - `cache-all-crates` (default false): when false, only crates the workspace depends on are
    kept.
  - `cache-workspace-crates` (default false, added 2.8.0): keep it false so the cache stays
    smaller.
  - `cache-bin` (default true, added 2.7.6): set it to false when tools come from
    `taiki-e/install-action`.
  - `cache-directories`: extra directories to cache.
  - `lookup-only`: checks for an entry without restoring it.
  - `cache-provider`: `github`, `buildjet` or `warpbuild`.
- **macOS:** works around cargo#8603 / actions/cache#403 corruption, applied on macOS only since
  2.7.5.
- **Windows:** no specific notes. Release notes mention a Windows path-validation fix. The
  "Slow post job cleanup" issue is open (#215).

**sccache with the GitHub Actions cache backend**
([sccache GHA docs](https://github.com/mozilla/sccache/blob/main/docs/GHA.md)):

- **Setup:**
  - Set `SCCACHE_GHA_ENABLED=on` and expose `ACTIONS_RESULTS_URL` / `ACTIONS_RUNTIME_TOKEN`.
  - `SCCACHE_GHA_RW_MODE=READ_ONLY` gives read-only PR runs.
  - `SCCACHE_GHA_VERSION` purges the cache.
- **Same cache service, so the same 10 GB per-repository limit and the same eviction**
  (Inferred: it stores entries through the Actions cache service; its docs do not state the
  quota). It stores **one cache entry per compiled crate**, so the 200 uploads/min limit applies.
  The docs say that when the limit is hit, "the storage might not be performed".
- It does not cache linking or incremental work, so it does not help with the Windows link times.

**Other options**

- **Cache only `~/.cargo`:** `cache-targets: false`, or actions/cache on
  `~/.cargo/registry/{index,cache}` and `~/.cargo/git/db`. A few hundred MB; it saves downloads,
  not compiling.
- **cargo-chef:** Docker-layer oriented (`cargo chef prepare/cook`). On bare GitHub runners it
  adds nothing over rust-cache, which already caches only dependency artifacts (Inferred).

---

## 4. Faster Rust builds on Windows and macOS runners

| Lever | Facts and source | Expected gain |
|---|---|---|
| **Dev Drive / ReFS** (`samypr100/setup-dev-drive@v4`) | Inputs: `drive-size` (default 2GB, keep below ~15 GB on public runners), `drive-format` (ReFS), `drive-type` (Dynamic/Fixed; Fixed is faster), `trusted-dev-drive`, `env-mapping` (for example `CARGO_HOME,{{ DEV_DRIVE }}/.cargo`), `workspace-copy`. Native Dev Drive needs Windows build 10.0.22621 or later, which windows-2025 has ([README](https://github.com/samypr100/setup-dev-drive)). Put the cache step **before** it. | README claims "about 25% or more on average" for IO-heavy builds (project claim). Microsoft measured 14% (Dev Drive) and 28% (with CoW) on C# ([MS devblog 2023](https://devblogs.microsoft.com/engineering-at-microsoft/dev-drive-and-copy-on-write-for-developer-performance/)). **No published Rust-on-GHA measurement found.** |
| **D: drive instead** | astral-sh/uv's script: on standard GitHub runners "a `D:` drive is present and has similar or better performance characteristics than a ReFS dev drive". On larger runners it creates a Dev Drive on C: and uses `fsutil devdrv enable /disallowAv` and `fsutil devdrv trust` ([uv setup-dev-drive.ps1](https://raw.githubusercontent.com/astral-sh/uv/main/.github/workflows/setup-dev-drive.ps1)). The windows-2025 image dropped D: on 2025-07-14 and restored it on 2025-08-18 (runner-images release notes via [newreleases](https://newreleases.io/project/github/actions/runner-images/release/win25%2F20250817.1)). **Unconfirmed** whether D: still exists on the current `windows-latest` (Windows Server 2025 with VS2026, migrated 8–15 June 2026, [changelog](https://github.blog/changelog/2026-05-14-github-actions-upcoming-image-migrations)). | Moving `CARGO_HOME` and `CARGO_TARGET_DIR` to D: is cheap to try. Pitfall: rust-cache and clippy must use the same target dir (uv hit this). |
| **Defender** | nextest says antivirus slows builds and tests; exclude CARGO_HOME, repo and target, or use a Dev Drive ([nexte.st Windows](https://nexte.st/docs/installation/windows/)). Real-time monitoring on GitHub images was disabled via runner-images PR 5969 (referenced by [GitLab MR 5279](https://gitlab.com/gitlab-org/gitlab-runner/-/merge_requests/5279)). **Unconfirmed** for the current image. `Add-MpPreference -ExclusionPath` is harmless to add. | Unknown; small if real-time protection is already off. |
| **`CARGO_INCREMENTAL=0`** | rust-cache already sets it. matklad recommends it for CI ([Fast Rust Builds](https://matklad.github.io/2021/09/04/fast-rust-builds.html)). With it off, `codegen-units` defaults to 16 instead of 256 ([Cargo profiles](https://doc.rust-lang.org/cargo/reference/profiles.html)). | Smaller target and cache. |
| **Debuginfo off** | `debug = false` gives "20–40%" faster dev builds; `"line-tables-only"` keeps line numbers with "most of the compile time benefits" ([perf book](https://nnethercote.github.io/perf-book/build-configuration.html)). It also shrinks target dirs, caches and nextest archives a lot (matklad). Use `CARGO_PROFILE_TEST_DEBUG=line-tables-only` and `CARGO_PROFILE_DEV_DEBUG=…` env vars in CI only. | **20–40% compile time**, the largest documented single gain; it also helps the 10 GB problem. |
| **`split-debuginfo`** | The default is `unpacked` on macOS when debuginfo is on ([Cargo profiles](https://doc.rust-lang.org/cargo/reference/profiles.html)). It does nothing once debuginfo is off. | Small; skip it. |
| **Linker** | Linux x86_64: **rust-lld is the default since Rust 1.90.0 (2025-09-18)**. On ripgrep: link 7x faster, incremental 40% faster, from-scratch debug build 20% faster ([Rust blog](https://blog.rust-lang.org/2025/09/01/rust-lld-on-1.90.0-stable)). **Windows MSVC: not the default** ([metabug #71520](https://github.com/rust-lang/rust/issues/71520), still open). Opt in with `[target.x86_64-pc-windows-msvc] linker = "rust-lld.exe"` ([users forum](https://users.rust-lang.org/t/rust-on-windows/134315)). macOS: no rust-lld default found; Xcode's linker is used. | Windows: unmeasured. Each test binary is linked separately, so link time matters with many integration test binaries. |
| **codegen-units** | Raising it does not speed up debug builds (already 16 or 256). Lowering it slows compiles ([perf book](https://nnethercote.github.io/perf-book/build-configuration.html)). | Leave it. |
| **Fewer test binaries** | Merging `tests/*.rs` into one binary per crate cuts link steps and nextest process overhead. This matters most on Windows (slow process creation per nextest docs). | Inferred; unmeasured. |
| **macOS arm64** | Standard `macos-latest` has **3 M1 vCPUs and 7 GB RAM** (next section). That is the bottleneck: shard tests rather than tune flags. XProtect can slow tests (nextest docs). | Sharding (Q6). |

---

## 5. Concurrency and runner specs (public repositories, 2026)

From [GitHub-hosted runners reference](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)
(fetched 2026-12-01). **Public repositories, standard runners, free and unlimited minutes:**

| Label | CPU | RAM | SSD | Arch |
|---|---|---|---|---|
| `ubuntu-latest` (24.04) | 4 | 16 GB | 14 GB | x64 |
| `ubuntu-24.04-arm` | 4 | 16 GB | 14 GB | arm64 |
| `windows-latest` (Server 2025 + VS2026) | 4 | 16 GB | 14 GB | x64 |
| `windows-11-arm` | 4 | 16 GB | 14 GB | arm64 |
| `macos-latest` (macOS 26, arm64) | **3 (M1)** | **7 GB** | 14 GB | arm64 |
| `macos-15-intel`, `macos-26-intel` | 4 | 14 GB | 14 GB | x64 |

- Private repositories get 2 vCPU / 8 GB on Linux and Windows.
- `ubuntu-slim` has 1 vCPU / 5 GB.

**Concurrency** ([Limits](https://docs.github.com/en/actions/reference/limits)):

| Plan | Total concurrent jobs | Concurrent macOS jobs |
|---|---|---|
| Free | 20 | 5 |
| Pro | 40 | 5 |
| Team | 60 | 5 |
| Enterprise | 500 | 50 |

- Limits apply per account.
- The macOS limit is shared between standard and larger runners.
- Support can raise limits.
- The job time limit is 6 h.

**Larger runners are not free for public repositories:** "Larger runners are billed for public
repositories" ([Actions billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions)).
Larger runners also need a Team or Enterprise plan
([Limits](https://docs.github.com/en/actions/reference/limits) lists no Free or Pro values).
`macos-latest-xlarge` is 5 M2 cores and 14 GB
([larger runners](https://docs.github.com/en/actions/reference/runners/larger-runners)).

---

## 6. Splitting one per-OS job into parallel jobs

**Pattern** (official nextest example:
[reuse-build-partition-example](https://github.com/nextest-rs/reuse-build-partition-example)):

```yaml
build-windows:
  runs-on: windows-latest
  steps:
    - checkout; toolchain; rust-cache (shared-key: windows-test, save-if: main only)
    - run: cargo nextest archive --workspace --archive-file nextest-windows.tar.zst
    - uses: actions/upload-artifact@v7
      with: { path: nextest-windows.tar.zst, archive: false, compression-level: 0, retention-days: 1 }
clippy-windows:            # parallel to build; can share the dependency cache (restore-only)
  runs-on: windows-latest
  steps: [checkout, toolchain, rust-cache (same shared-key, save-if: false), cargo clippy ...]
test-windows:
  needs: build-windows
  strategy: { matrix: { part: [1, 2, 3] } }
  runs-on: windows-latest
  steps:
    - checkout (same commit, same path); install nextest only (taiki-e/install-action)
    - uses: actions/download-artifact@v5
    - run: cargo-nextest nextest run --archive-file nextest-windows.tar.zst --partition slice:${{ matrix.part }}/3
```

Facts behind it:

- **upload-artifact v7**
  ([README](https://github.com/actions/upload-artifact)):
  - Limit of 500 artifacts per job; artifacts are immutable (`overwrite: true` replaces one).
  - Retention 1–90 days (default 90).
  - `compression-level: 0` is recommended for files that do not compress further, such as an
    archive that is already zstd.
  - `archive: false` uploads one file unzipped.
  - The README states no per-artifact size cap.
- **Artifact storage** draws on the account's shared allowance: 500 MB on Free, 1 GB on Pro, 2 GB
  on Team, 50 GB on Enterprise; $0.25/GiB-month above it
  ([Limits](https://docs.github.com/en/actions/reference/limits),
  [billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions)).
  - **Unconfirmed** whether artifacts in public repositories count against it; the docs do not
    exempt them.
  - Use `retention-days: 1` and delete artifacts after the run (or `geekyeggo/delete-artifact`) so
    archives of several hundred MB do not accumulate.
- **Archive size:** dominated by test binaries with debuginfo. `debug = "line-tables-only"` or
  `false` in CI shrinks it a lot (Inferred from the perf book and matklad).
- **Transfer time:** artifact upload/download goes through the same Azure blob backend as the
  cache. No official throughput figure was found (**Unconfirmed**). Expect tens of seconds for a
  few hundred MB.
- **Cost per extra job:**
  - checkout + nextest install + archive download is about 1–2 minutes of fixed overhead
    (Inferred).
  - The test jobs need no Rust toolchain and no rust-cache.
  - macOS jobs count against the **5 concurrent macOS jobs** limit per account, shared with other
    repos and PRs.
  - Total jobs count against 20 (Free) or 40 (Pro).
- **Same-OS reuse only:** a Windows archive serves only Windows jobs, and likewise for macOS.

---

## What this means for a 15-minute PR gate

Ranked by expected saving per effort. Estimates are Inferred from the measured numbers in the
brief plus the sources above.

1. **Stop PR runs from writing caches; save only from `main`.**
   - Change: `save-if: ${{ github.ref == 'refs/heads/main' }}` on every rust-cache step, plus one
     `shared-key` per OS and profile.
   - PR caches live in `refs/pull/N/merge` and nobody else can reuse them. They are the likely
     cause of the 9.3 GB of Linux caches that evict Windows and macOS.
   - Expected: Windows/macOS caches survive, so the **20-min cold Windows test build becomes a
     warm build (roughly 5–8 min, unmeasured)**.
   - Cost: zero. Requires a regular push or schedule on `main` to keep caches warm.
2. **CI-only debuginfo reduction.**
   - Change: `CARGO_PROFILE_DEV_DEBUG=line-tables-only` (or `0`) and the same for
     `CARGO_PROFILE_TEST_DEBUG`, as env vars in the workflow.
   - Expected: 20–40% compile time (perf book), and much smaller caches and archives, which
     reinforces item 1.
   - Coverage builds are unaffected (llvm-cov does not need DWARF; Inferred).
3. **Split each OS job: build+archive → N test shards, with clippy/lints/ac-trace/ui in parallel
   jobs.**
   - **macOS:** the 16-min serial slow tests become 3 slices of about 5–6 min each. Ceiling: 5
     concurrent macOS jobs per account.
   - **Windows:** build (warm) plus 2–3 test slices. Clippy runs in its own job (7 min) instead of
     in series.
   - Expected wall clock per OS: max(build + transfer + slowest shard, clippy), about 12–15 min
     once caches are warm.
4. **Windows file system:**
   - Put `CARGO_HOME` and `CARGO_TARGET_DIR` on D: if it exists. Otherwise use
     `samypr100/setup-dev-drive@v4` (ReFS, Fixed, `trusted-dev-drive: true`).
   - Add Defender exclusions.
   - Optionally use `linker = "rust-lld.exe"` for MSVC.
   - Expected: about 10–25% on Windows build and test (project claims; no Rust-on-GHA
     measurement).
   - Pitfall: rust-cache `workspaces:` must point at the moved target dir.
5. **Coverage under 15 min:**
   - Option a, small and documented: exclude the already-sharded slow tests from the coverage run
     (nextest filterset). The slow tests' own shards still run them uninstrumented.
   - Option b, larger and unconfirmed: sharded coverage via `show-env` + instrumented
     `nextest archive` + `--partition` + profraw artifacts + one `cargo llvm-cov report` job.
     Same commit, path, toolchain and archive everywhere. It is not officially supported
     ([#281](https://github.com/taiki-e/cargo-llvm-cov/issues/281) open), so spike it first.
   - Expected: 14.6 min becomes about 8–10 min (a) or about 6–8 min per shard plus about 2 min
     for the report (b).
6. **Raise the cache limit above 10 GB.**
   - Allowed for user-owned repos on **Pro** with a payment method, at $0.07/GiB-month (20 GB is
     about $0.70/month at most).
   - **Not available on the Free plan.** No free raise exists for public repos (Unconfirmed that
     public repos are treated the same; nothing says otherwise).
   - A small paid safety net; item 1 is still needed.
7. **Not recommended:**
   - **sccache-GHA:** same quota, per-object upload rate limit, no link caching.
   - **cargo-chef:** Docker-only benefit.
   - **Larger runners:** billed even for public repos, need Team or Enterprise.
   - **Lowering codegen-units:** slower.

**Unconfirmed items worth a probe before relying on them:**

- D: drive on the current `windows-latest`.
- Real-time Defender state on the current image.
- Artifact quota for public repos.
- An end-to-end sharded llvm-cov merge.
- Whether actions/cache v4+ still uses gzip on Windows.
