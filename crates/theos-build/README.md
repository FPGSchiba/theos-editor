# theos-build

Library. The build-script code that the binaries share: today the commit that `theos --version`
and `theos-mcp --version` report (P49 §5.9). It is used only as a `[build-dependencies]` entry of
the binaries; no other crate depends on it, and it has no dependencies of its own.

A binary's `build.rs` is one call:

```rust,ignore
fn main() {
    theos_build::emit_commit();
}
```

`emit_commit` sets `THEOS_COMMIT` for `env!("THEOS_COMMIT")`:

- a non-blank `THEOS_COMMIT` from the environment first, so a packager can name the commit;
- else `git rev-parse HEAD` in the crate's folder (`CARGO_MANIFEST_DIR`), through the git command
  line (G6);
- else `unknown` (no git, or a build from an archive).

It tells cargo to run the script again when `THEOS_COMMIT` changes and when the files of this
worktree that `git rev-parse --git-path` names change: `HEAD`, `packed-refs`, `logs/HEAD` and, on
an attached `HEAD`, the branch's ref (or its folder while the ref is packed). It never panics and
never fails the build.

- `commit`: the decisions as pure functions over a git runner and an existence check, so unit
  tests cover them without a repository.
- `lib.rs`: `emit_commit`, which wires the real `git` program and prints the `cargo:` lines.
