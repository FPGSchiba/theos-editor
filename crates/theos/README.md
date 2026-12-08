# theos

Binary. The command line of a content project. It only parses arguments and prints; every decision
lives in `theos-studio`, so the editor and MCP get the same results.

## Commands

```text
theos check     [<folder>] [--staged | --binaries <folder>] [--json]
theos ledger    [<folder>] [--json]
theos formalism [<folder>] [--json]
theos schema    [<kind>] [--project <folder>] [--json]
theos new       <kind> [<id>] [--title <text>] [--set <field>=<value>]... [--project <folder>] [--json]
theos gen     list | describe <generator> | run <generator> <recipe> --seeds <list> --out <folder>
              [--recipe-file <file>] [--input <key>=<value>]... [--from <file>] [--project <folder>] [--json]
theos hook install [<folder>] [--force] [--json]
theos review  list [--all] | show <entry> | approve <entry> | reject <entry> --note <text>
              [--project <folder>] [--json]
theos session list | pause <id> | resume <id> | close <id> [--remove] [--project <folder>] [--json]
```

- `check` prints every finding of the project, with the severities the project configures. With
  `--binaries <folder>`, or a `binaries_root` in the user settings, it also checks the binaries.
  `--staged` checks the snapshot that git would commit, not the working tree; the hook runs it.
  It checks no binaries, so `--staged` and `--binaries` together are an invalid flag (exit 2).
- `ledger` prints the reveal ledger of every truth.
- `formalism` regenerates the Shared Formalism mirror and prints each path it wrote.
- `schema` lists every kind and rule; `schema <kind>` describes one kind in full. It needs no
  project.
- `new` makes a record from the template of its kind (`templates/records/<kind>.template.md`),
  in the folder where the kind belongs. Without a template it starts from a skeleton: `id`,
  `kind`, `title` and `status: draft` where the kind has them, and an empty body. It writes
  nothing when the record would introduce an error.
- `hook install` writes git's `pre-commit` hook, which runs `theos check --staged`, and the same
  script as `pre-merge-commit`, which git runs instead for the merge commit of `git merge`. It
  prints the path of each, then any backup. A hook that is not ours is refused unless `--force`
  keeps it as `<hook>.before-theos`; when either file is refused, neither is written.
  Cherry-pick, rebase and revert run neither hook.

- `review` works the queue of agent proposals. `list` prints one line per pending entry (`--all`
  adds approved and rejected ones): id, significance, state, summary, records. `show` prints per
  file a header `path (id)`, the changed fields (`~ key: old -> new`) and the body word by word as
  `[-old-]{+new+}`, line by line: the changed lines with one line of context, `…` for the rest,
  then the findings of the merged result; a wait or a conflict is a note on
  stderr instead. `approve` prints the new commit's id; when the human has uncommitted edits to a
  record it touches it prints `approval waits: uncommitted edits to <ids>; ...` on stderr and exits
  3. `reject` needs `--note`.
- `session` lists the agent sessions, pauses and resumes one (a paused session's propose calls
  fail with "paused"), and closes one. `close --remove` also deletes the branch and registry file
  of a session whose entries are all approved or rejected; a pending entry refuses it.

- `gen` works the generators of the project. `list` prints one line per generator, `describe` its
  recipes and inputs. `run` runs a recipe over seeds (`1-4`, `1,5,9`, `1-3,8`) into a run folder that
  must not exist or be empty; it exits 1 when a seed failed and 130 on Ctrl+C. `--input` takes JSON
  when the value parses, else text; `--recipe-file` gives a recipe to a built-in generator.

A `<folder>` or `--project` given is the project root and must hold `theos.toml` (else exit 2).
Without one, the project is the nearest folder at or above the current one that holds
`theos.toml`; `schema` then also runs outside a project, without the configured severities.

## Output

Text is the default. Stdout carries only the result; notes and the summary (`2 errors, 1 warning`)
go to stderr, errors as `error: <message>`. `--json` prints one pretty-printed JSON document on
stdout instead; the summary is part of it.

A finding is one line:

```text
path:line:column: severity rule: message
path: severity rule: message
```

The second form is for a finding without a position. `path` is relative to the project and uses
`/`; line and column start at 1, and the column counts Unicode scalar values. P49's problem
matcher reads these lines, so the format does not change without it.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | The command ran and found no error. Warnings are allowed. |
| 1 | `check` ran and found at least one error. No other command uses 1. |
| 2 | The command could not run: no project, git missing or failing, an I/O error, an invalid flag, a refused `new`, `hook install`, `review` or `session` command. |
| 3 | `review approve` waits: the human has uncommitted edits to a record the entry touches. |

## Tests

`tests/cli/` runs the binary against the fixture project in `../theos-studio/tests/fixtures/`,
including commits and merges through the installed hooks. `tests/smoke.rs` runs `theos` without arguments.
