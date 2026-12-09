# P21 · World kinds: enemies, spawns, quests — phase spec

Status: proposed · 9 Dec 2026 · repo of the build: `theos-editor`
Source: `docs/specs/00-umbrella.md` §3 P21, version 19; `docs/specs/data-model.md` §6, §7
(Enemies, World, Story), §9.4, §9.5, §11, §12; the P20 layout in `tower-of-theos` (templates,
`tools/guides/write-a-quest.md`); the kinds, index and lore rules of P02, P03 and P04; the propose
path of P07 and the read tools of P48. Scope and acceptance criteria come from there; this spec
decides how.

## 1. Goal

After P21, the editor knows the three world kinds that P20 laid out in the content project:

- **Enemies and spawns.** `enemy` and `spawn` are kinds of the Codex part, with the fields of data
  model §7. A spawn says what appears at a place: enemies, or hostile people, factions or npcs.
- **Quests with a flow.** `quest` is a kind of the Scripts part. Its body has steps
  (`## Step <n> — <name>`) with the fourteen attributes of data model §9.5. The editor builds the
  quest's flow from the arrows (`next::`, `on::`, `after::`), finds steps that cannot be reached,
  paths that never end, arrows to missing steps and loops nobody meant, and lists every path from
  step 1 to an ending.
- **Lore on every path.** never-confirm, no-overshoot and reveal-order judge the clues a quest
  reveals on each path. The place, clue and dialogue rules of beats also hold for steps. A
  dialogue that a step with outcomes uses must have a section for each outcome. Quests that
  contain each other are an error.
- **Over MCP.** `quest_flow` returns a quest's steps, arrows, paths and findings; `quest_propose`
  proposes a quest the way `script_propose` proposes a script. A dialogue, a spawn and a place
  list the quest steps that use them.

## 2. Acceptance criteria (verbatim from the umbrella)

CE-11.1 (P03) covers the kinds of the data model as they stood in umbrella version 1. Enemy, spawn
and quest get their schemas here, style in P26.

**CE-57 Enemies and spawns**
- CE-57.1 `enemy` and `spawn` have schemas registered by their editor parts; every corpus record of
  these kinds validates or reports exact errors.
- CE-57.2 A spawn's `of` accepts enemy, faction, people and npc and rejects any other kind; a
  `threat` outside 1–5 is an error.

**CE-58 Quest steps and flow**
- CE-58.1 A corpus quest parses into its steps with every attribute of data model §9.5; steps are
  addressable as `Q-012#2`; the body round-trips byte for byte.
- CE-58.2 An unreachable step, a path that never reaches `ends::`, a `next::`, `on::` or `after::`
  naming a missing step, and a loop without `repeat:: true` are each findings with their line.
- CE-58.3 never-confirm, no-overshoot and reveal-order run on every path of a quest: a fixture
  whose second branch overshoots a truth fails while its first branch alone would pass.
- CE-58.4 A step's `at` outside the quest's `where`, a revealed clue whose `where` lacks the step's
  place, and a dialogue whose speaker is neither in the step's `with` nor the giver are findings.
- CE-58.5 A step with `on::` outcomes and a `dialogue::` reports every outcome that has no section
  in that dialogue.
- CE-58.6 A step with `quest::` completes with that quest; quests that contain each other through
  `quest::` are a finding.

**CE-59 Quests over MCP**
- CE-59.1 `quest_flow` returns a quest's steps, arrows, paths and findings over stdio.
- CE-59.2 `quest_propose` creates a review entry; a proposal with blocking findings returns them
  and commits nothing.
- CE-59.3 A dialogue lists the quest steps that use it, a spawn the steps that fight it, and a
  place the quests that pass through it, all derived.

## 3. Scope

In scope:
- the kinds `enemy` and `spawn` (Codex part) and `quest` (Scripts part), registered like every
  other kind (`theos_content::parts`);
- one grammar for sectioned bodies: beats and steps share the parser, the facts, the index slots,
  the body rules and the renderer (§5.3);
- the quest flow: graph, structural findings, paths (`theos_content::quest`, §5.5–§5.6);
- the lore and story rules on quests (§5.7–§5.10);
- the derived uses of CE-59.3 in the record view (`theos_studio`) and in `codex_read` (§5.11);
- the MCP tools `quest_flow` and `quest_propose` (§5.12);
- fixtures in the corpus and the rule table entries.

Out of scope:
- the quest screen and flow editor in the UI (P24); P21 adds no screen. The Codex shows enemies
  and spawns like any record, and its "Used by" list reads the new relations (§5.11);
- pins of spawns on maps (P22); the `style` kind (P26);
- tuning numbers of enemies and spawns (data model §7: the engine adds them later);
- a cycle check of a quest's front-matter `requires` (no AC asks for it; see §9 ruling 12);
- content records in `tower-of-theos` (none of these kinds exist there yet; the corpus is this
  repo's fixtures, §5.14).

## 4. Decisions

### 4.1 Decided by Jann (9 Dec 2026)

| Question | Decision |
|---|---|
| How are steps parsed? | Generalise beats: one sectioned-body grammar. Each kind names its heading word and an attribute table with value shapes; scripts and quests share parser, facts, index slots, body rules and renderer. |
| What is a path? | A **run**: one play-through. Each `on::` is a choice (one outcome taken); a `next::` with several steps opens all of them; `after::` waits for all. A path is a set of steps with a "happens before" order. A loop marked `repeat` runs once per path. |
| How are paths bounded? | Enumerate with a cap (256). Beyond it, a warning, and the lore rules judge the paths found. |
| Which quests pass through a place? | Quests with a step `at::` the place or a place inside it, and quests whose `where` names it. |

### 4.2 Sources read (9 Dec 2026)

- `crates/theos-content/src/body/beat.rs`: beats are read with a fixed heading word (`Beat `) and
  one global shape table (`at`, `with`, `says`, `reveals` → links; `when` → bare word). Every
  other key keeps a raw value. Steps need shapes beats do not have.
- `crates/theos-content/src/kinds/spec.rs`: `BodyGrammar { beats, beat_tokens, notes, verbatim }`.
- `crates/theos-content/src/index/resolve/dangling.rs`: `[[S-004#3]]` already resolves against
  the beat numbers of any kind whose grammar has beats; steps get `Q-012#2` from the same code.
- `crates/theos-content/src/lore/reveals.rs`, `parts/codex/rules/{never_confirm,no_overshoot,
  reveal_order}.rs`, `parts/scripts/rules/*`: the guardrails judge a clue and each beat
  `reveals::` link; reveal-order judges clues by availability; the story rules (`story/beat-at`,
  `story/reveal-where`, `story/reveal-gate`, `story/says-rejected`) run on scripts.
- `crates/theos-mcp/src/tools/script_propose.rs`, `theos_studio::propose::script`: the pattern
  `quest_propose` follows.
- `crates/theos-studio/src/codex_view/relation.rs`: "Used by" groups backlinks with a relation
  read from the slot.
- `tower-of-theos` `origin/main` (b997ca4): templates for enemy, spawn and quest; the guide
  `tools/guides/write-a-quest.md` with the synthetic quest `Q-9901`; a test-side checker
  `tools/repo_checks/repo_checks/quests.py`. That checker is stricter than the data model in one
  place (an `after::` step must also have an arrow into the waiting step); the editor follows the
  data model (§9 ruling 7).

### 4.3 Probes

- `petgraph` (docs.rs, Context7, 9 Dec 2026): `algo::tarjan_scc` returns the strongly connected
  components of a directed graph; `visit::Dfs` and `algo::has_path_connecting` give reachability.
  `petgraph` is not yet in `Cargo.lock`. The build confirms both on the pinned toolchain in its
  first task and records the version in the plan.

### 4.4 Approaches considered

| Part | Chosen | Rejected and why |
|---|---|---|
| Step parser | One sectioned-body grammar | A separate `body/step.rs` duplicates heading and attribute scanning, index slots and body rules |
| Path model | Runs (choices branch, `next::` forks, `after::` joins) | Graph paths treat parallel `next::` as alternatives and ignore joins, so reveal-order across parallel branches is wrong |
| Path bound | Enumeration with a cap | A dataflow fixpoint scales without a cap but cannot always name one concrete path in a message and is harder to read |
| Graph algorithms | `petgraph` | Hand-written Tarjan and DFS (directive 2) |
| Rule placement | Flow rules as lore rules of the Scripts part, on the quest's facts | Kind checks see only the front matter; body rules cannot read other records |

## 5. Design

### 5.1 Parts, and the tool or crate each one uses

| Part | Where | Tool or crate |
|---|---|---|
| `enemy`, `spawn` kinds | `theos_content::parts::codex::{enemy,spawn}` | the kind registry (P03) |
| `quest` kind | `theos_content::parts::scripts::quest` | the kind registry |
| Sectioned bodies | `theos_content::body::section` (was `body::beat`) | `pulldown-cmark` events, as today |
| Section renderer | `theos_content::body::section::render` | custom (writing our own syntax) |
| Quest flow and paths | `theos_content::quest::{flow,paths}` | `petgraph` (SCC, reachability); path enumeration is custom (§5.6) |
| Rules | `theos_content::parts::scripts::rules::*`, `parts::codex::rules::*` | the lore rule registry (P04) |
| Uses (CE-59.3) | `theos_studio::codex_view` | the index's backlinks and place chain (P03) |
| `quest_flow` view | `theos_studio::views::quest` | `serde` |
| `quest_propose` | `theos_studio::propose::quest` | P07's propose path |
| MCP tools | `theos-mcp/src/tools/{quest_flow,quest_propose}.rs` | `rmcp` (G7) |

### 5.2 Enemy and spawn (CE-57)

`enemy`, Codex part, flat in `enemies/`, slug ids, status optional:

| Field | Type | Req. |
|---|---|---|
| `bands` | `Links(band)` | no |
| `threat` | `Integer { min: 1, max: 5 }` | no |
| `role` | `Enum(swarm, brute, ranged, elite, boss)` | no |

`spawn`, Codex part, `Placement::UnderParent("parent")`, slug ids, status optional:

| Field | Type | Req. |
|---|---|---|
| `parent` | `Link(floor, location)` | yes |
| `of` | `Links(enemy, faction, people, npc)` | yes |
| `threat` | `Integer { min: 1, max: 5 }` | no |
| `density` | `Enum(low, medium, high)` | no |

Both bodies are prose (`BodyGrammar::PROSE`); a `## Look` section is ordinary prose (§9.9 is
P26's). The existing checks then give CE-57.2 without new code: `link/kind` rejects an `of` item of
any other kind, `schema/value` rejects a `threat` outside 1–5. The Atlas part does not exist yet;
`spawn` registers with the Codex part, and P22 does not register it again (§9 ruling 1).

### 5.3 Sectioned bodies: beats and steps (CE-58.1)

`BodyGrammar.beats` and `BodyGrammar.beat_tokens` become one field:

```rust
pub struct SectionGrammar {
    pub word: &'static str,                 // "Beat" or "Step"
    pub attributes: &'static [AttributeSpec],
}
pub struct AttributeSpec {
    pub key: &'static str,
    pub shape: Shape,
    pub repeats: bool,                      // `on::` may come once per outcome
}
pub enum Shape {
    Link(&'static [Target]),                // one wikilink
    Links(&'static [Target]),               // wikilinks joined by ", "
    BeatLinks(&'static [Target]),           // wikilinks with a `#<n>` fragment, joined by ", "
    Token(&'static [&'static str]),         // one of the listed bare words
    Numbers,                                // positive integers joined by ", "
    Outcome,                                // `<slug> → <n>` (U+2192, one space each side)
    Text,                                   // free text, not empty
}
```

- A heading `## <word> <n> — <name>` starts a section; a level-2 heading that starts with
  `<word> ` but does not read like that is `body/beat-heading`, and an attribute line that does
  not read `key:: value` is `body/beat-attribute`, as for beats today (the ids keep their names;
  the messages say "beat" or "step"). In a quest,
  `## Beat 1 — x` is an ordinary heading, and `## Step 1 — x` is in a script.
- The parsed type `Beat` becomes `Section` and `AttributeValue` gains the variants `Numbers`
  (each number with its span), `Outcome` (outcome text and span, step number and span) and `Text`.
  A value that does not fit its shape is a `body/attribute-value` error at the value, with line
  and column, and the attribute is dropped from the facts. `body/when` keeps its id for `when::`;
  `body/attribute-count` judges every `Link` shape (`at::`, `quest::`); `body/attribute-duplicate`
  skips keys with `repeats`; `body/attribute-unknown` reads the kind's table. Messages say "beat"
  or "step" after the grammar's word.
- An outcome is a slug (`^[a-z0-9]+(-[a-z0-9]+)*$`) because it names a dialogue section (§5.9).
  Two `on::` lines of one step with the same outcome are a `body/attribute-duplicate` error.
- The script's table is today's (`at`, `with`, `says`, `reveals` as links, `when` as a token), so
  scripts parse and report exactly as before. The quest's table is data model §9.5:

| Key | Shape | Targets / words |
|---|---|---|
| `at` | `Link` | location, floor |
| `with` | `Links` | npc, faction, people |
| `do` | `Text` | |
| `fights` | `Links` | spawn, enemy |
| `dialogue` | `Links` | dialogue |
| `script` | `BeatLinks` | script |
| `reveals` | `Links` | clue |
| `when` | `Token` | T1, T2, T3 |
| `next` | `Numbers` | |
| `on` | `Outcome`, repeats | |
| `after` | `Numbers` | |
| `quest` | `Link` | quest |
| `ends` | `Token` | success, failure |
| `repeat` | `Token` | true |

- **Facts and index.** A section's links are stored as beat links are today, with their section
  number, so `Q-012#2` resolves through `link/dangling` (its message names the word: "`Q-012` has
  no step 9"; "only scripts and quests have beats or steps"). The slot text in the index stays
  `beat:<key>` (no index format change; §9 ruling 3). `FactBeat` becomes `FactSection` and carries
  what the flow needs: `next`, `after` (numbers with spans), `on` (outcome, number, spans),
  `ends`, `repeat`, plus the existing `when`. Records of kind `dialogue` carry the titles and
  spans of their level-2 headings in their facts (for §5.9).
- **Round trip.** Parsing never rewrites text. CE-58.1 is proven three ways: the corpus quest
  reads and writes unchanged byte for byte (CE-09.1/CE-10.4 path); its intro and its section spans
  tile the body without gap or overlap; and the renderer, given the parsed sections of a quest in
  canonical form, writes the body back byte for byte.
- **Renderer.** `render_sections(word, &[SectionDraft])` replaces `render_beats`; a
  `SectionDraft` holds the name, the number, the attribute values in the table's order and the
  prose. `script_propose` keeps its request shape and maps it onto drafts.

### 5.4 The quest kind

`quest`, Scripts part, flat in `story/quests/`, id `^Q-[0-9]{3,}$`, status required:

| Field | Type | Req. |
|---|---|---|
| `type` | `Enum(main, trial, side)` | yes |
| `giver` | `Link(npc, faction, people)` | no |
| `where` | `Links(band, floor, location)` | yes |
| `requires` | `Links(quest)` | no |

Body: `SectionGrammar { word: "Step", attributes: QUEST_STEPS }`, no notes.

### 5.5 The flow and its structural findings (CE-58.2, CE-58.6)

`theos_content::quest::Flow` is built from a quest's `FactSection`s (index facts, so the rules
and `quest_flow` read the same thing). Steps that share a number are left to
`body/beat-number` and take no part in the flow (one fault, one finding, as `single_beats` does
today).

Arrows: `next:: a, b` gives an arrow to each; `on:: o → n` gives an arrow labelled `o`; `after::
a, b` gives a **wait** of the step on `a` and `b` (not an arrow). Graph work uses a
`petgraph::graphmap::DiGraphMap<u32, Arrow>`.

Rules (Scripts part, `On::Kinds(&["quest"])`, severity error, class fixed unless said):

| Rule | Finding | Where |
|---|---|---|
| `quest/no-start` | The quest has steps but none numbered 1. The other flow rules then stop. | first step heading |
| `quest/missing-step` | A `next::`, `on::` or `after::` names a step that does not exist. | the number |
| `quest/unreachable` | A step that no path takes (§5.6). When paths were cut at the cap: a step that no arrow chain from step 1 reaches. When the step is reached by arrows but waits (`after::`) on steps no path takes together, the message says so. | the step heading |
| `quest/no-ending` | A path never reaches `ends::`, in one of three forms: (a) a step without `ends::` and without arrows out; (b) a step from which no `ends::` step can be reached; (c) a path stops at a join: its waiting step waits for a step this path does not take. (a) and (b) once per step; (c) once per `after::` number, naming the first path that stops there. | (a), (b) the heading; (c) the `after::` number |
| `quest/loop` | A strongly connected component (`tarjan_scc`) of more than one step, or a step with an arrow to itself, where no step has `repeat:: true`. | the first arrow in file order that stays inside the component and points to a step at or above it in the file |
| `quest/too-many-paths` | More than 256 paths; warning, configurable. | step 1's heading |
| `quest/nesting` | A chain of `quest::` links leads back to this quest (a self-link included). It runs on each quest of the chain. | the `quest::` link that leads into the chain |

`quest/nesting` reads other quests through the `Context`, so the lore step re-runs it when a quest
of the chain changes. The cycle search in `lore/cycle.rs` is generalised from a field slot to any
slot, so it walks `beat:quest` links as it walks `after` (directive 1).

A step with `quest::` completes when that quest completes (CE-58.6). Inside this quest's flow the
step is one step like any other; `quest_flow` marks it with the quest it waits for.

### 5.6 Paths (runs)

A path is one play-through, found by `theos_content::quest::paths`:

1. Start: step 1 is open; nothing is done.
2. Repeat: take an open step whose `after::` steps are all done, in ascending number order; mark
   it done. Its `next::` targets open. If it has `on::` lines, the path splits: one copy per
   outcome, each opening that outcome's target. Targets that are done already do not open again
   (a loop closes; §5.5's `quest/loop` judges whether it may).
3. The path is finished when no open step can be taken. It is **complete** when it holds at least
   one `ends::` step; its endings are the `ends::` values of its steps.
4. An incomplete path whose last split took an arrow back into a component with `repeat:: true` is
   one more lap of an intended loop and is dropped. Any other incomplete path stops at a join, at
   a dead end or in a loop and is reported by `quest/no-ending` or `quest/loop`; it is not a path
   of the quest.
5. Order inside a path: step `x` happens before step `y` when `y` is reached from `x` through the
   arrows this path took (`next::`, its chosen `on::`) and the waits (`after::`). Steps of parallel
   branches that neither reaches are **alongside** each other: the player may do them in either
   order.
6. Paths are deduplicated by their choices (step, outcome) and enumerated depth-first in
   ascending outcome-line order; at 256 complete paths enumeration stops (`quest/too-many-paths`).

A path is written in messages and in `quest_flow` as its steps in the order they were taken with
the chosen outcome after a choosing step: `1 (accept) → 2 → 3 → 4 → 5`. The synthetic `Q-9901`
of the content guide has two paths: `1 (accept) → 2 → 3 → 4 → 5` ending in success and
`1 (decline) → 6` ending in failure.

### 5.7 Lore rules on every path (CE-58.3)

The lore rules gain `quest` in their `On::Kinds`:

- **`lore/never-confirm`, `lore/no-overshoot`** (guardrails, G8). The driver `reveals::judge`
  judges each `reveals::` link of each step as it judges a beat's link. A breach belongs to the
  clue, not to the order, so the finding sits on the link once and names the first path through
  the step ("Step 4, on the path 1 (refuse) → 4, places C-031, which moves T-012 past its target
  …"), or says "on no path" for a step no path takes. A fixture whose second branch places an
  overshooting clue fails on that link; the same quest without the second branch passes.
- **`lore/reveal-order`** (configurable, default error) judges each path:
  - (a) for a clue `c` revealed at step `s` and each clue `a` in `c`'s `after`: when the path
    reveals `a`, at least one step that reveals it happens before `s`, or is `s` itself with `a`
    listed before `c`. A path that does not reveal `a` at all leaves `a` to the clue's own
    availability rule (P04).
  - (b) for the truth `t` of `c` with state `σ`: when the path reveals clues of `t` with a lower
    state, at least one clue of the nearest lower state the path reveals happens before `s`.
  A finding sits on the `reveals::` link of `c` in `s`, once per link, naming the first path that
  breaks it and how many others do.
- The reveal ledger lists quest steps that place a clue next to script beats, because both are
  `beat:reveals` links (P04 §5.7, `placed_by`); its text says "step" for a quest.

### 5.8 Places, clues and speakers (CE-58.4)

- `story/step-at` (new id, same code as `story/beat-at`): a step's `at::` lies inside none of the
  quest's `where` places. A step without `at::` is not checked.
- `story/reveal-where` and `story/reveal-gate` run on quests as well (their `On` gains `quest`):
  a revealed clue whose `where` lacks the step's place (or a place above it, as for beats), and a
  clue whose `gate` is above the step's `when::`.
- `story/dialogue-speaker` (new): a `dialogue::` link whose dialogue's `speaker` is neither an id
  in the step's `with::` nor the quest's `giver`. Exact ids: an npc in `with::` does not stand for
  its faction (§9 ruling 6). A dialogue without a valid speaker has its own finding and is skipped.

### 5.9 Outcome sections (CE-58.5)

`story/outcome-section` (new, error, fixed): a step with `on::` lines and `dialogue::` links; for
each linked dialogue and each outcome, the dialogue has a level-2 heading whose text is the
outcome exactly (`## pay`). One finding per missing (dialogue, outcome), on the outcome text of
the `on::` line, naming the dialogue: "Step 2's outcome `refuse` has no `## refuse` section in
vass-thanks". Dangling and wrong-kind dialogue links are skipped (their findings exist).

### 5.10 Rule summary

| Rule | Kinds | Severity | Class |
|---|---|---|---|
| `body/attribute-value` | script, quest | error | fixed |
| `quest/no-start`, `quest/missing-step`, `quest/unreachable`, `quest/no-ending`, `quest/loop`, `quest/nesting` | quest | error | fixed |
| `quest/too-many-paths` | quest | warning | configurable |
| `story/step-at`, `story/dialogue-speaker`, `story/outcome-section` | quest | error | fixed |
| `story/reveal-where`, `story/reveal-gate` | script, quest | as today | as today |
| `lore/never-confirm`, `lore/no-overshoot` | clue, script, quest | error | guardrail |
| `lore/reveal-order` | clue, quest | error | configurable |

Every new rule is one module and one `register_rule` line (directive 1); `rules::all` lists them
without change.

### 5.11 Uses (CE-59.3)

All derived at read time from the index, nothing stored (data model §11):

- **Steps that use a record.** The record view (`theos_studio::codex_view`) gains `steps: Vec<StepUse>`
  with `{ quest: RecordRef, step: u32, step_name, relation }`, one row per backlink from a quest
  step: a dialogue lists the steps whose `dialogue::` names it, a spawn or an enemy the steps whose
  `fights::` names it, a clue the steps that reveal it, a script the steps whose `script::` names
  one of its beats. Rows are ordered by quest id, then step.
- **Quests through a place.** For a band, floor or location the view gains `quests:
  Vec<QuestThrough>` with `{ quest: RecordRef, steps: Vec<u32>, in_where: bool }`: every quest with
  a step whose `at::` is the place or a place inside it (by the place chain, P03), and every quest
  whose `where` names the place. `steps` lists the step numbers inside the place.
- **"Used by".** `relation()` reads a backlink from a quest step as `step <n> · <key>` (`step 2 ·
  dialogue`) and one from a script beat as today ("in a beat").
- `codex_read` returns the view, so all three are available over MCP; the Codex UI shows the
  "Used by" text and leaves the new lists to P24.

### 5.12 MCP tools (CE-59)

- **`quest_flow`** (read tool, beside `codex_read`): input `{ id }`; output
  `{ quest: RecordRef, steps: [StepView], arrows: [ArrowView], paths: [PathView], truncated: bool,
  findings: [FindingView] }`. `StepView` has the number, name, line and every attribute of §5.3
  (links as ids, `script` as `S-004#3`, `on` as `{ outcome, step }`), and `completes_with` for a
  `quest::` step. `ArrowView` is `{ from, to, by: "next" | "on" | "after", outcome? }`. `PathView`
  is `{ steps, choices: [{ step, outcome }], endings }`. `findings` are the findings of the quest
  record from the index (all rules, not only flow). An unknown id or a record of another kind is a
  tool error that says so.
- **`quest_propose`** (propose tool, beside `script_propose`): input `{ summary, id?, title, type,
  giver?, where, requires?, text?, steps: [StepDraft] }`, where a `StepDraft` has the name, every
  attribute of §5.3 (`next`, `after` as numbers, `on` as `{ outcome, step }`) and the prose. Steps
  are numbered from 1 in the order given; arrows refer to those numbers. The renderer writes the
  body; P07's propose path previews, judges and commits it as one review entry. A proposal with
  blocking findings returns them and commits nothing (P07 `ProposeError::Rejected`), and the
  refusal text is the one `script_propose` gives. A renderer error (a line break in a one-line
  value, a bad id, prose with a `## ` line) is `invalid` before anything runs.

### 5.13 Errors and logging

Flow building and path enumeration are pure and never fail on content (P04 L5): malformed input is
a finding. The only error type is the store's (`FactError`). `quest_flow` logs at `debug` the
number of paths and whether it was cut.

### 5.14 Fixtures and tests

All fixtures are synthetic and marked so (ids from the reserved 9901–9999 numbers and `sample-`
slugs, as the content guide reserves them):

- **Corpus** (`crates/theos-content/tests/fixtures/corpus/records`): one enemy, two spawns (one
  under a floor, one under a location), the guide's quest `Q-9901` and its dialogue, and one quest
  with a `repeat` loop and a `quest::` step; the places, npc and clue they link. CE-09.1 and
  CE-10.4 then cover them. `data-model-kinds.toml` gains the three kinds.
- **Rejected/malformed**: an enemy with `threat: 6` and an unknown `role`; a spawn whose `of`
  names a clue and a location; a quest step with a malformed value of each shape; with exact
  expected findings (CE-57.1).
- **Flow**: one small quest per finding of §5.5, each also checked for not producing the others;
  a quest of eight two-way choices (256 paths, no warning) and one of nine (warning).
- **CE-58.3**: a quest with `on:: a → 2`, `on:: b → 3`, where step 3 reveals a clue that
  overshoots its truth: the finding names the path `1 (b) → 3`; the same quest without step 3 and
  its outcome has none. A reveal-order fixture with two parallel branches (alongside) and one
  sequential path (before).
- **MCP**: `quest_flow` and `quest_propose` over stdio against a fixture project, as P48 and P07
  test their tools.

### 5.15 How each AC is proven

| AC | Test |
|---|---|
| CE-57.1 | the registry lists `enemy` and `spawn` under their parts; corpus records validate; rejected fixtures report exactly the expected findings |
| CE-57.2 | spawn `of` with each allowed kind passes, with a clue and a location fails (`link/kind`); `threat` 0 and 6 fail, 1 and 5 pass |
| CE-58.1 | `Q-9901` parses into six steps with every attribute; `[[Q-9901#2]]` resolves and `[[Q-9901#9]]` is dangling; byte-for-byte round trip, tiling and render-back (§5.3) |
| CE-58.2 | one fixture per finding of §5.5, each asserting rule id, line and column |
| CE-58.3 | §5.14 CE-58.3 fixtures |
| CE-58.4 | `story/step-at`, `story/reveal-where` on a step, `story/dialogue-speaker` (and a speaker that is the giver passes) |
| CE-58.5 | a step with three outcomes and two dialogues missing different sections: exactly those findings |
| CE-58.6 | `quest_flow` marks the `quest::` step with the quest; a two-quest chain and a self-link give `quest/nesting` on each quest |
| CE-59.1 | `quest_flow` over stdio returns steps, arrows, both paths of `Q-9901`, and the findings of a broken quest |
| CE-59.2 | `quest_propose` creates an entry listed by `review_list`; a proposal that overshoots is refused with the finding and leaves the branch unchanged |
| CE-59.3 | `codex_read` of the dialogue, the spawn and the floor of the corpus returns the steps and quests |

### 5.16 Document changes in this PR

- `docs/specs/phases/P21-world-kinds.md` (this file).
- `docs/status.md`: P21 → `spec-pr`.

The data model is not changed. This spec reads two of its open points as rulings (§9 rulings 5
and 7).

## 6. Interfaces other phases use

| Interface | Used by |
|---|---|
| `SectionGrammar`, `Shape`, `Section`, `render_sections` | P24 (quest screen), any later sectioned body |
| `theos_content::quest::{Flow, paths}` and `PathView` | P24 (flow editor draws arrows and paths) |
| `quest_flow` view (`theos_studio::views::quest`) | P24, the theos-design plugin (CE-19/27/31 row of the umbrella) |
| `StepUse`, `QuestThrough` in the record view | P24, P25 (Atlas: spawns and the steps that fight them) |
| `spawn` kind | P22 (pins of spawns; it adds the Atlas as a second editor part without registering the kind again) |
| `enemy` kind | P26 (looks and styles of enemies) |

## 7. Risks

| Risk | Mitigation |
|---|---|
| Generalising beats changes script behaviour | The script table is today's; every existing beat test runs unchanged; a corpus diff of findings before and after the refactor is empty except for message wording that names the word |
| Path explosion on real quests | The cap and the warning; `quest_flow` says `truncated`; structural findings do not depend on paths |
| The "runs" semantics surprises writers (alongside vs before) | Messages name the path and say "alongside" when two steps are parallel; the content guide's example has exactly that case and passes |
| Renaming `beat` types touches many files | The slot text in the index stays `beat:`; the rename is a mechanical first task with no behaviour change, reviewed on its own |
| Lore rules re-run too often | Flow rules read only the subject's facts; `quest/nesting` and the lore rules read through `Context`, so the incremental index re-runs exactly the subjects that read a change (P04) |

## 8. Review Focus — inputs most likely to break it

1. Step headings: `## Step 01 — x`, `## Step 1 - x` (hyphen), `## Step 1 —` (no name), setext
   headings, a heading inside a callout, a step after a `## Notes` section.
2. Attribute values: `next:: 2,3` (no space), `next:: 0`, `on:: pay -> 3`, `on:: Pay → 3`,
   `on:: pay → 3` twice, `script:: [[S-004]]` (no beat), `script:: [[Q-001#2]]`, `quest:: [[Q-1]],
   [[Q-2]]`, `ends:: done`, `repeat:: yes`, `do::` empty.
3. Flow: two steps numbered 2; arrows to step 0; a step with both `next::` and `on::`; a step with
   `ends::` and arrows out; `after::` on itself; `after::` on a step that comes later only on
   another branch; a join after a choice (never opens); a self-loop with and without `repeat`;
   nested loops where only the outer one has `repeat`; a quest with steps but no step 1; a quest
   with no steps.
4. Paths: parallel branches that both reveal clues of one truth; a choice inside a `repeat` loop;
   exactly 256 and 257 paths; two endings on one path (success and failure on parallel branches).
5. Nesting: `quest::` to itself; a three-quest chain; a chain through a dangling id; the cycle
   fixed in one record (incremental re-run of the others).
6. Speakers and outcomes: a dialogue with no speaker; a speaker that is the giver but not in
   `with::`; a dialogue section `## Refuse` for outcome `refuse`; a level-3 `### refuse`.
7. Uses: a place with quests through a child location; a quest whose `where` names a band and a
   step at a floor inside it; a renamed spawn (P06 rename) and its `fights::` links.

## 9. Rulings (Claude's calls)

1. Ruling: `spawn` is registered by the Codex part only; the Atlas (P22) shows spawns without
   registering the kind — a kind has one registering part (P03's registry refuses two) — cost if
   wrong: P22 moves the registration line.
2. Ruling: the parsed type is renamed from `Beat` to `Section` and `FactBeat` to `FactSection`,
   while beat numbers in links keep their column — one name for one thing in code that now serves
   two kinds — cost if wrong: a larger first diff.
3. Ruling: the index slot text stays `beat:<key>` for steps — no index format change and no
   rebuild of existing caches — cost if wrong: one rename and a cache rebuild later.
4. Ruling: an attribute value that does not fit its shape is one new rule, `body/attribute-value`,
   while `body/when` keeps its id — settings may name `body/when` already — cost if wrong: two
   ids for related faults.
5. Ruling: an outcome is a slug — it names a dialogue section and the content repo's checker
   already requires it — cost if wrong: outcomes with capitals or spaces need a mapping to
   headings.
6. Ruling: a dialogue speaker must equal an id in `with::` or the giver, without the holder chain
   — the data model says "is in `with::`" — cost if wrong: false findings for a faction dialogue
   with one of its npcs present.
7. Ruling: `after:: a` does not require an arrow from `a` into the waiting step (the content
   repo's test-side checker does) — the data model only says the step waits — cost if wrong: one
   more finding, added in a later phase.
8. Ruling: never-confirm and no-overshoot judge every step's `reveals::` once, naming a path,
   rather than once per path — the breach belongs to the clue, and one fault gives one finding —
   cost if wrong: duplicate findings per path.
9. Ruling: reveal-order on a path leaves a clue that the path does not reveal to P04's
   availability rule — a quest is not the only place clues are found — cost if wrong: missed
   ordering faults across quests.
10. Ruling: the path cap is 256 and the warning is configurable — hand-written quests stay far
    below; a writer may silence it for a hub quest — cost if wrong: one constant.
11. Ruling: a step's choice is fixed per path, so a `repeat` loop is walked once — lore rules need
    the set and order of reveals, not lap counts — cost if wrong: none for the rules; `quest_flow`
    shows one lap.
12. Ruling: no cycle check of the front-matter `requires` between quests in this phase — no AC
    asks for it and `quest/nesting` covers containment — cost if wrong: a deadlocked quest chain
    found in play-testing; one more rule using the same cycle search.
13. Ruling: the Codex UI gets only the new "Used by" wording; the lists of §5.11 are shown by P24
    — P21 has no UI AC — cost if wrong: one panel later.

## 10. Left to the builder

- The exact `petgraph` version and whether `GraphMap` or `Graph` fits better.
- How `FactSection`'s flow attributes are stored in the index (columns or one encoded column), as
  long as facts round-trip and the index fingerprint changes.
- Message wording within the forms given above.
- The order of tasks, with the beat-to-section rename first.
