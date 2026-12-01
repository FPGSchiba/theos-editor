// Closing the window over unsaved changes (spec §5.7): the dialog lists every dirty record, Save
// saves them all, and a save that does not go through keeps the window open.

import { beforeEach, expect, test, vi } from 'vitest';

import type { SaveOutcome } from './save';

const state = vi.hoisted(() => ({
  asked: [] as { title: string; text: string; choices: readonly string[] }[],
  choice: 'Cancel',
  outcomes: [] as SaveOutcome[],
  saved: [] as string[],
  dirty: new Set<string>(),
}));

vi.mock('../../../lib/state/dialog.svelte', () => ({
  ask: (title: string, text: string, choices: readonly string[]) => {
    state.asked.push({ title, text, choices });
    return Promise.resolve(state.choice);
  },
}));

vi.mock('./save', () => ({
  isSaved: (outcome: SaveOutcome) => outcome === 'saved' || outcome === 'unchanged',
  saveSession: (s: { key: string }) => {
    state.saved.push(s.key);
    return Promise.resolve(state.outcomes.shift() ?? 'saved');
  },
}));

vi.mock('./session.svelte', () => ({
  sessionOf: (key: string) => (state.dirty.has(key) ? { key, dirty: true } : { key, dirty: false }),
  closeSession: () => undefined,
}));

const { codexTabs } = await import('../tabs.svelte');
const { mayCloseWindow } = await import('./closing');

/** A record tab of the synthetic id `id`. */
const tabOf = (id: string) => ({
  key: `world/${id}.md`,
  id,
  path: `world/${id}.md`,
  title: id,
  kind: null,
});

beforeEach(() => {
  state.asked.length = 0;
  state.saved.length = 0;
  state.outcomes = [];
  state.dirty = new Set(['world/synthetic-one.md', 'world/synthetic-two.md']);
  codexTabs.records = [tabOf('synthetic-one'), tabOf('synthetic-clean'), tabOf('synthetic-two')];
  codexTabs.active = 0;
});

test('the_dialog_lists_every_dirty_record', async () => {
  state.choice = 'Cancel';
  expect(await mayCloseWindow()).toBe(false);
  expect(state.asked).toEqual([
    {
      title: 'Save 2 records before closing?',
      text: 'Unsaved changes: synthetic-one, synthetic-two.',
      choices: ['Save', "Don't save", 'Cancel'],
    },
  ]);
  expect(state.saved).toEqual([]);
});

test('a_save_that_does_not_go_through_keeps_the_window_open', async () => {
  state.choice = 'Save';
  state.outcomes = ['saved', 'rejected'];
  expect(await mayCloseWindow()).toBe(false);
  expect(state.saved).toEqual(['world/synthetic-one.md', 'world/synthetic-two.md']);
});

test('save_closes_once_all_saved_and_dont_save_closes_at_once', async () => {
  state.choice = 'Save';
  expect(await mayCloseWindow()).toBe(true);
  state.saved.length = 0;
  state.choice = "Don't save";
  expect(await mayCloseWindow()).toBe(true);
  expect(state.saved).toEqual([]);
});

test('no_dirty_record_closes_without_asking', async () => {
  state.dirty = new Set();
  expect(await mayCloseWindow()).toBe(true);
  expect(state.asked).toEqual([]);
});
