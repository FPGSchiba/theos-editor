// The ids of the layout presets, one per rail entry (P11 §5.6). Plain data, so a page test (which
// cannot load Svelte components) can read it. A new preset adds its id here and its file to
// `presets.ts`; `presets.test.ts` fails when the two lists differ.

/** The id of every layout preset. */
export const PRESET_IDS = [
  'codex',
  'atlas',
  'graph',
  'scripts',
  'concepts',
  'maps',
  'review',
  'changes',
  'code',
  'settings',
] as const;

/** The id of one layout preset. */
export type PresetId = (typeof PRESET_IDS)[number];
