// The active tab's session and mode (spec §5.2, CE-35.2): a failure to open for editing is cleared
// by a later success of that tab and shown only under that tab; a tab switch asks the draft of a
// session that a recheck marked while it was in the background (ruling R51).

import { EditorState, type TransactionSpec } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';

import { pages, shownError } from '../pages.svelte';
import { codexTabs, activeKey } from '../tabs.svelte';
import { chooseMode, openActiveSession } from './active.svelte';
import { DRAFT_DELAY_MS, recheckDrafts, startDrafts } from './draft.svelte';

const ipc = vi.hoisted(() => ({ drafts: [] as unknown[], opened: {} as Record<string, unknown>, fail: true }));

vi.mock('../../../lib/ipc/bindings', () => ({
  commands: {
    recordDraft: (...args: unknown[]) => {
      ipc.drafts.push(args[0]);
      return Promise.resolve({ status: 'ok', data: null });
    },
  },
}));

// A session needs a DOM; these tests need only that opening it answers or fails.
vi.mock('./session.svelte', () => ({
  modeOf: () => 'read',
  sessionOf: () => undefined,
  setMode: () => undefined,
  openSession: (tab: { key: string }) =>
    ipc.fail ? Promise.reject(new Error('synthetic failure')) : Promise.resolve(ipc.opened[tab.key]),
}));

const X = { key: 'world/x.md', id: 'x', path: 'world/x.md', title: 'x', kind: 'floor' };
const Y = { key: 'world/y.md', id: 'y', path: 'world/y.md', title: 'y', kind: 'floor' };

beforeEach(() => {
  vi.useFakeTimers();
  codexTabs.records = [X, Y];
  codexTabs.active = 0;
  pages.error = null;
  ipc.drafts = [];
  ipc.fail = true;
});

afterEach(() => {
  vi.useRealTimers();
});

// AC: CE-35.2
test('a_failed_then_successful_open_for_editing_clears_its_error', async () => {
  await chooseMode('write');
  expect(pages.error?.key).toBe('world/x.md');
  ipc.fail = false;
  await chooseMode('write');
  expect(pages.error).toBeNull();
});

// AC: CE-35.2
test('a_background_tabs_error_is_not_shown_under_the_active_tab', async () => {
  await chooseMode('write');
  codexTabs.active = 1;
  expect(shownError(activeKey())).toBeNull();
  codexTabs.active = 0;
  expect(shownError(activeKey())?.key).toBe('world/x.md');
  pages.error = { key: null, text: 'synthetic: no file' };
  expect(shownError('world/y.md')?.text).toBe('synthetic: no file');
});

// AC: CE-35.2
test('a_tab_switch_asks_the_marked_sessions_draft_once', async () => {
  const view = (): EditorView => {
    const fake = {
      state: EditorState.create({ doc: 'Synthetic.\n' }),
      dispatch(spec: TransactionSpec): void {
        fake.state = fake.state.update(spec).state;
      },
    };
    return fake as unknown as EditorView;
  };
  ipc.opened = { 'world/x.md': {}, 'world/y.md': {} };
  ipc.fail = false;
  const stops = [X, Y].map((tab) => startDrafts({ key: tab.key, path: tab.key, view: view() }));
  // Both sessions spend their retries; the recheck asks the active x and marks y.
  await vi.advanceTimersByTimeAsync(10 * 60_000);
  recheckDrafts(activeKey());
  await vi.advanceTimersByTimeAsync(10 * 60_000);
  // Switching to y asks y once after the pause, and nobody else.
  ipc.drafts = [];
  codexTabs.active = 1;
  openActiveSession();
  await vi.advanceTimersByTimeAsync(DRAFT_DELAY_MS);
  expect(ipc.drafts).toEqual(['world/y.md']);
  for (const stop of stops) {
    stop();
  }
});

// AC: CE-35.2
test('a_reload_error_survives_a_tab_switch_and_a_mode_change', async () => {
  ipc.fail = false;
  ipc.opened = { 'world/y.md': {} };
  pages.error = { key: 'world/y.md', cause: 'reload', text: 'synthetic: could not be reloaded' };
  codexTabs.active = 1;
  openActiveSession();
  await vi.advanceTimersByTimeAsync(0);
  expect(shownError(activeKey())?.text).toBe('synthetic: could not be reloaded');
  await chooseMode('write');
  expect(shownError(activeKey())?.text).toBe('synthetic: could not be reloaded');
});
