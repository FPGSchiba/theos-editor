# theos-mcp

Binary. The read-only MCP server of a Theos content project, over stdio.

```text
theos-mcp [--project <folder>]
```

- Without `--project` it uses the nearest folder at or above the current one that holds
  `theos.toml`. With it, the folder must hold `theos.toml`; it is never searched upward.
- A start outside a project does not end the process: every tool call answers with an error
  result that names the reason, and the project opens on the first call after `theos.toml`
  exists.
- stdout carries only the protocol. Logs go to stderr, filtered by `THEOS_LOG` (default `warn`),
  for example `THEOS_LOG=debug`.
- Exit code 0 when stdin closes. Exit code 2 when the server cannot start or the MCP handshake
  fails. After the handshake, rmcp 3.12 treats a failed stdin read as closed input and only
  logs a failed stdout write, so the server then exits with 0.
- `--version` is not offered yet.

## Tools

The server never changes the project's files: the read tools only read, and the propose tools
write to a session's own worktree and branch, never to the human's working tree. Every tool's
parameters are a JSON object, and an unknown parameter is an error result.

| Tool | Parameters | Answers |
|---|---|---|
| `project_info` | none | folder, schema version, cache, record counts per kind, rule severities, finding counts, guides, tools |
| `codex_search` | `query`, `limit` (1-100, default 20) | the best hits, with where the words match |
| `codex_read` | `id` or `path` (exactly one), `from` (`project`, default, or `session`: this session's worktree) | one record: text, links, backlinks, children, findings, effective lens with beliefs, and the reveal ledger of a truth |
| `codex_list` | `kind`, `status`, `folder`, `offset`, `limit` (1-500, default 100) | the records that match all filters, ordered by path |
| `codex_graph` | `id`, `depth` (1-3, default 1), `direction` (`out`, `in`, `both`) | the records around one record, by distance, and the links between them |
| `ledger_check` | `id` (optional: one truth) | the reveal ledger and the findings of the `lore/` rules |
| `session_open` | `brief`, `scope` (folders a proposal may touch) | the session of this process: id, branch, brief, scope, reserved id blocks |
| `codex_propose` | `summary`, `steps` (create, edit, set, write, delete, rename) | one review entry: id, significance, findings; or a refusal that starts `rejected`, `locked`, `out of scope`, `behind`, `invalid`, `paused` or `closed` |
| `script_propose` | `summary`, `title`, `where`, `beats` | a script as a review entry, with the same refusals |
| `gen_catalogue` | none | the generators in effect with their recipes and inputs |
| `gen_run` | `generator`, `recipe`, `seeds` (1-64 distinct), `inputs`, `parent`, `from` | starts a run for a map or concept record and answers at once with the run id and the queued seeds |
| `gen_runs` | `run`, `wait_s` (0-60) | the runs of the project, newest first, or one run in full with every seed's state, results and outputs |
| `gen_pick` | `run`, `seed`, the notes addressed, `summary` | proposes keeping a done seed as the parent's next version: one review entry |
| `note_add` | `record`, `text`, `version`, `summary` | proposes a note on a map or concept record: one review entry |
| `note_resolve` | `record`, `note`, `resolved_by` or `dropped`, `summary` | proposes closing an open note: one review entry |
| `review_list` | `session` (`self` or an id), `state` | the review entries, newest first, with the note of a rejected one |

One `theos-mcp` process is one session: it opens on the first propose call and closes when stdin
closes. The human decides with `theos review` (spec `docs/specs/phases/P07-agent-sessions-review-mcp-propose.md`
§5.12).

## Marks

Every record a result names carries two marks, next to its `id`:

- `never`: the record is a truth with target `never`. Claude must never confirm it.
- `locked`: the reasons the record cannot be changed over MCP (`canon`, `formalism`, `style`,
  `never`). A locked record is still readable in full.

This holds for search hits, links, backlinks, lens values and beliefs, graph nodes, ledger truths,
clues, places and scripts.

## Prompts

The guides of the project's `tools/guides/*.md` are served as MCP prompts, one per guide, and a
new guide appears without a restart.

## Claude Code

Claude Code starts a project's MCP server in the project folder, so `.mcp.json` needs no
argument:

```json
{
  "mcpServers": {
    "theos": { "command": "theos-mcp" }
  }
}
```

To serve a fixed project, add `"args": ["--project", "<folder>"]`.

## Adding a tool

One module in `src/tools/` with its own `#[tool_router(router = <name>_router)]` block, and one
`+` in `tools::router`. Every tool calls `tools::run`, and its description ends with the shared
`read_only_note!()`.
