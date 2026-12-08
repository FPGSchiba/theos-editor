# theos-check

A GitHub Action that runs the released `theos check` on a content project and shows its findings
as annotations on the commit and the pull request (P49 spec §5.10, CE-17.3).

## Use

```yaml
jobs:
  theos-check:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: FPGSchiba/theos-editor/actions/theos-check@v0.1.0-rc.2
```

The action runs the `theos` of the release whose tag it is used at: `@v0.1.0-rc.2` runs
`theos 0.1.0-rc.2`. Use it at a release tag `v*`; a branch or a commit fails with a message.
It runs on Windows, Linux on X64 and macOS runners.

What it does:

1. picks the archive of the runner (`docs/release.md` §3);
2. downloads it and `SHA256SUMS` from the GitHub Release of the tag with `gh release download`;
3. checks the archive against its own line of `SHA256SUMS`, then unpacks it;
4. adds the problem matcher `theos-check.json`, runs `theos check <project> <args>`, removes the
   matcher and ends with the exit code of the check: 0 passes, 1 fails the job on error findings,
   2 fails it when the check could not run (no project, a bad argument), the ref is not a release
   tag, this runner's OS has no archive, or `SHA256SUMS` has no line for it; a missing release or a
   failed download or checksum fails the step with the exit code of `gh` or `sha256sum`/`shasum`.

## Inputs

| Input | Default | What |
|---|---|---|
| `token` | the workflow's own token | A token that can read the releases of `FPGSchiba/theos-editor` |
| `project` | `.` | The project folder, relative to the workspace |
| `args` | empty | Extra arguments for `theos check`, split at spaces, such as `--binaries <folder>` |

## The token

`FPGSchiba/theos-editor` is public, so the workflow's own token (`github.token`) reads its
releases and the input can be left out. A fork that is private passes a token that can read its
releases, for example from a secret:

```yaml
      - uses: <owner>/theos-editor/actions/theos-check@v0.1.0-rc.2
        with:
          token: ${{ secrets.THEOS_RELEASES_TOKEN }}
```

## Annotations

The matcher reads the two line forms of `theos check`:

- `path:line:column: severity rule: message` (owner `theos-check-position`);
- `path: severity rule: message`, for a finding without a position (owner `theos-check`).

The paths are relative to the project, so the annotations land on the right files only when the
project is the root of the repository, as tower-of-theos's is. A path with a `:` (possible on
Linux and macOS only) gets no annotation; its line still shows in the log.

## Setup for tower-of-theos

One step: add the job of [Use](#use) to a workflow of tower-of-theos that runs on pushes and pull
requests, at the tag of a published release. Its first run with a finding shows the annotation,
the proof end to end of CE-17.3.
