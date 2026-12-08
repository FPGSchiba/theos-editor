# theos-studio

Library. Projects, layered settings, editor-part registry, command layer, agent sessions, review
queue, generators, LLM client and binaries folder.

After phases P05 and P06 the crate provides the workspace, the checks and the JSON views that
`theos` prints and that later phases serve again, the repo lock and the command layer. After P46 it
also reads git by record: changes, diffs and history. The rest arrives in P07 and later phases.

## What P05 provides

| Item | What it does |
|---|---|
| `Workspace` | A project with its kind registry and its index, opened once. `open(root)` and `find(start)` sync the index; `find_root` finds the project above a folder. When another process holds the cache (`IndexError::Contended`), the index lives in memory instead, and `is_in_memory()` says so |
| `StudioError`, `report` | The error of the crate. `report` writes an error with each cause once; `theos` prints it after `error:` and P48 uses it for error results |
| `check` | The findings of the project with configured severities, plus the warnings of the binaries folder (`Binaries`, `BinariesFolder`, `binaries_folder`) |
| `check_staged` | Judges the snapshot git would commit, read through `theos-vcs`, and returns a `StagedCheck`: `blocks()`, `errors()`, `warnings()`. Paths are judged as git's index spells them, also when the disk spells a file or the project folder otherwise (a case-only rename). The working tree, the cache on disk and the repository stay as they are, and no lock is taken |
| `introduced` | The error findings a change introduces beyond the counts a `FindingCounts` allows per path and rule; the verdict of the command layer uses it, so it also refuses a record `create` makes |
| `create` | Makes a new record from the template of its kind and runs P06's `Create` with it, so it is written only when it introduces no error, behind the repo lock like every command |
| `install_hook` | Writes git's `pre-commit` hook, which runs `theos check --staged`, and the same script as `pre-merge-commit` for the merge commit of `git merge`; both files are judged before either is written |
| `user_settings` | Reads where the user settings are and the `binaries_root` they name |
| `schema` | The kinds and rules as data |
| `views` | The JSON shapes of check, ledger, new, schema and hook results; every key is always present, an absent value is `null` |

## What P06 provides

- the repo lock (`lock`): an OS file lock on `.theos/cache/lock` that lets one process at a time
  change a project, with `.theos/cache/lock.owner` naming the holder;
- the `Workspace`: a project with its editor-part registry and index;
- the command layer: `Create`, `Write`, `Edit`, `Patch`, `Delete` and `Rename` plan their
  changes, and `Workspace::run` takes each through one pipeline: the repo lock, a fresh index,
  the base check, the preview, the verdict (a command that introduces an error is rejected), the
  write, the reindex and the route's finish. `Rename` renames an id with its file, its child
  folder, a concept's or map's versions and every link the index knows, in one command. The
  human route keeps the undo journal; P07 adds the agent route behind the same `Route` trait;
- undo and redo: `Workspace::undo` and `Workspace::redo` play a journal entry back through the
  same pipeline, to the exact bytes. `Scope::Newest` takes the newest entry, `Scope::Record` the
  newest entry that changed one file. The journal lives in memory and keeps the last 100
  commands.

## What P46 provides

| Item | What it does |
|---|---|
| `changes`, `Changes`, `RecordChange` | git's status of the project grouped by record: each changed record with its id, kind, title, paths (project and git spelling, also before a rename), staged and unstaged `Change`, `untracked` and `conflict`; `files` holds the changed paths that are no records. Records are told by their bytes, never by the index, so nothing is synced or locked. A path whose bytes cannot be read goes to `files` with a warning |
| `diff`, `Side`, `FileDiff` | The diff of one file or record: `Staged`, `Unstaged`, a `Commit` against its first parent, or `Between` two versions. A record gives `theos-content`'s field and body diff, any other text file a word diff |
| `history`, `HistoryEntry` | The commits of a record by id, newest first, across renames of the file and of the id, each with the record's path and id in that commit. A rename not yet committed is followed from its old path |
| `repo_path` (internal, not public API) | The one mapping from git's path to a project path (below the project folder, under the repository's `Folding`); `changes`, `diff`, `history` and the staged check use it |

## What P11 provides

`codex_view`, the Codex-only views of the editor's Codex screen, built on P48's `codex` queries
and plain `Serialize` types that `theos-editor` maps to its IPC types:

- `tree(ws, tab)`: the Where, Who, Lore and Things tabs; kinds the registry does not know are
  left out, and a record whose parent dangles or lies on a cycle sits at the top level once;
- `record(ws, id, path)`: the header, the body as a block tree with resolved link chips, the
  lore table, the pictures, the front-matter rows in file order, the backlinks, "Used by" (with
  `relation(slot)`) and the findings; `path` picks the file of a duplicated id and never falls
  back to another file, and without it the first file by path answers;
- `query(ws, text, limit)`: the `#id`, `:kind` and `@people` prefixes over `codex::search`.

Their fixture is `tests/fixtures/projects/editor-codex/`, which `theos-editor`'s tests open too.

## What P07 provides

Spec: `docs/specs/phases/P07-agent-sessions-review-mcp-propose.md`.

- **Sessions** (`session`): one per `theos-mcp` process, each with its own git worktree under
  `.theos/cache/worktrees/<id>` and branch `agent/<id>`, a registry file, reserved id blocks, and
  pause, resume and close. Sessions never touch the human working tree or each other (§5.2).
- **Proposals** (`propose`): `codex_propose` and `script_propose` run steps in the session's
  worktree and commit one entry per call, after the same checks as a human edit (§5.5, §5.6).
- **Review** (`review`): `list` and `show` read the queue from git; `approve` applies one entry
  onto the human's branch as a commit with `Approved-by:` and `Proposal:` trailers, `reject`
  records a note (§5.9). Used by `theos review`, `theos session` and `theos-mcp`.

## What P09 provides

Spec: `docs/specs/phases/P09-generator-layer.md`. The `generate` module is the generator layer;
the settings page (`settings::generators`) merges the `[generators.<id>]` tables of the enabled
parts' defaults, the user settings and the project settings, in that order of first appearance.

| Item | What it does |
|---|---|
| `generate::Generator`, `SeedJob`, `RunEvent`, `GenError` | The trait every generator is used through, one seed's request, what a run reports and how it can fail (`ErrorClass`) |
| `generate::registry` (`Registry`, `catalogue`) | The generators in effect and the catalogue of their recipes; the adapter table `ADAPTERS` turns a `[generators.<id>]` table into a generator |
| `generate::adapters` | One module per adapter: `builtin` (generators linked into the build, such as `theos-maps`) and `process` (an external tool over the stdio protocol of `theos-gen-protocol`, stopped as a whole process tree). A new adapter is one module and one entry in `ADAPTERS` |
| `generate::request` | `RunRequest` becomes a `PreparedRequest`: seeds, recipe, inputs, `from` and the parent's open notes are checked, and input types that need more than the inputs rule are completed by the fillers in `FILLERS` (one module each, such as `feature`) |
| `generate::run` | `start` makes the run folder and its `run.json`, takes the owner lock (`owner.lock`) and returns a handle at once; the seeds run on worker threads admitted by the process's memory pool, and one writer thread writes `run.json`. `read_run`, `list_runs` and `discard` work from any process; a run can be cancelled |
| `generate::keep` | Keeps a seed as a version record: its outputs are copied hashed into the binaries folder and one P06 `Create` under the repo lock makes the record; the keep is appended to `s<seed>/kept.json` |
| `generate::notes` | Adds and resolves notes on a concept or map record as P06 commands built on `theos-content`'s parsed notes |

## Who uses what

| Phase | Uses |
|---|---|
| P06 | `Workspace` (`open`, `find`, `index_mut`), extended with its own `impl` blocks for the command layer and the repo lock; `introduced`, in its verdict. In turn `create` writes through P06's `Create` |
| P07 | `diff` with `Side::Between` for `theos review show`, an agent branch against `main` |
| P12 | Not `diff`, which reads only versions from git: P12 compares an unsaved edit with the saved record through `theos_content::diff::record` directly |
| P13 | `changes`, `diff` and `history` for the Changes screen; `Conflicted` entries for conflicts |
| P47 | `changes`, to stage a record by its paths (both paths of a rename); `check_staged`, so a commit blocks on the same findings as the hook; it holds the repo lock while git runs the hook, and the check never takes it |
| P48 | `Workspace`, the `views`, `report` and the contended-cache fallback, to serve the same results over MCP |
| P14 | `user_settings::binaries_root`, grown into the three layers of the settings |
