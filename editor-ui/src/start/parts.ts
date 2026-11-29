// The parts of the New project form (P14 §5.9): one box per part of the content build. The part
// ids are the layout presets' (`PRESET_IDS`) and `mcp`, which has a server but no rail button;
// `theos_studio::parts::content` is the registry they mirror, and `code` and `settings` are the
// ones it marks `always`.

import { PRESET_IDS, type PresetId } from '../parts/preset-ids';

/** A part the form lists. */
export interface PartChoice {
  /** The name a project lists in `[parts] enabled`. */
  id: string;
  /** The label of its box. */
  label: string;
  /** Whether the part is on in every project: its box is checked and cannot change. */
  always: boolean;
}

/** The label of each preset's part; a new preset fails to compile until it has one here. */
const LABELS: Record<PresetId, string> = {
  codex: 'Codex',
  atlas: 'Atlas',
  graph: 'Graph',
  scripts: 'Scripts',
  concepts: 'Concepts',
  maps: 'Maps',
  review: 'Review',
  changes: 'Changes',
  code: 'Code',
  settings: 'Settings',
};

/** The parts that are on in every project. */
const ALWAYS: ReadonlySet<string> = new Set(['code', 'settings']);

/** Every part the form lists: the optional ones in registry order, then the always-on ones. */
export const PARTS: readonly PartChoice[] = [
  ...PRESET_IDS.map((id): PartChoice => ({ id, label: LABELS[id], always: ALWAYS.has(id) })),
  { id: 'mcp', label: 'MCP server', always: false },
].sort((a, b) => Number(a.always) - Number(b.always));
