// The draft client (spec §5.5): `record_draft` runs once when a session opens and after each pause
// in typing. A check that is skipped (the workspace was busy, `null`) or that fails asks again by
// itself, so a session opened while the index was busy does not wait for the next keystroke.

import { EditorState, type TransactionSpec } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';

import { DRAFT_DELAY_MS, recheckDrafts, recheckIfStale, startDrafts } from './draft.svelte';

const ipc = vi.hoisted(() => ({
  calls: 0,
  /** The answers in turn; the last one repeats. */
  answers: [] as unknown[],
}));

vi.mock('../../../lib/ipc/bindings', () => ({
  commands: {
    recordDraft: () => {
      const answer = ipc.answers[Math.min(ipc.calls, ipc.answers.length - 1)];
      ipc.calls += 1;
      return Promise.resolve(answer);
    },
  },
}));

/** A view without a DOM: a state and a dispatch. */
function fakeView(text: string): EditorView {
  const view = {
    state: EditorState.create({ doc: text }),
    dispatch(spec: TransactionSpec): void {
      view.state = view.state.update(spec).state;
    },
  };
  return view as unknown as EditorView;
}

/** Lets the pending answers and timers of `ms` run. */
async function wait(ms: number): Promise<void> {
  await vi.advanceTimersByTimeAsync(ms);
}

beforeEach(() => {
  vi.useFakeTimers();
  ipc.calls = 0;
  ipc.answers = [];
});

afterEach(() => {
  vi.useRealTimers();
});

const SKIPPED = { status: 'ok', data: null };
const FAILED = { status: 'error', error: { kind: 'index', message: 'synthetic failure', findings: null } };

// AC: CE-35.2
test('a_skipped_check_asks_again', async () => {
  ipc.answers = [SKIPPED];
  const stop = startDrafts({ key: 'world/x.md', path: 'world/x.md', view: fakeView('Synthetic.\n') });
  await wait(0);
  expect(ipc.calls).toBe(1);
  await wait(DRAFT_DELAY_MS * 4);
  expect(ipc.calls).toBeGreaterThan(1);
  stop();
});

test('a_failed_check_asks_again', async () => {
  ipc.answers = [FAILED];
  const stop = startDrafts({ key: 'world/x.md', path: 'world/x.md', view: fakeView('Synthetic.\n') });
  await wait(0);
  expect(ipc.calls).toBe(1);
  await wait(DRAFT_DELAY_MS * 4);
  expect(ipc.calls).toBeGreaterThan(1);
  stop();
});

test('retries_are_bounded_and_stop_with_the_session', async () => {
  ipc.answers = [SKIPPED];
  const stop = startDrafts({ key: 'world/x.md', path: 'world/x.md', view: fakeView('Synthetic.\n') });
  await wait(10 * 60_000);
  const asked = ipc.calls;
  expect(asked).toBeLessThan(20);
  await wait(10 * 60_000);
  expect(ipc.calls).toBe(asked);
  stop();

  ipc.calls = 0;
  const stop2 = startDrafts({ key: 'world/y.md', path: 'world/y.md', view: fakeView('Synthetic.\n') });
  await wait(0);
  stop2();
  await wait(60_000);
  expect(ipc.calls).toBe(1);
});

// AC: CE-35.2
test('a_recheck_asks_again_once_and_resets_the_retries', async () => {
  ipc.answers = [SKIPPED];
  const stop = startDrafts({ key: 'world/x.md', path: 'world/x.md', view: fakeView('Synthetic.\n') });
  await wait(10 * 60_000);
  const spent = ipc.calls;
  // A neighbouring record changed (a sync, a save): the draft is asked again after the pause.
  recheckDrafts('world/x.md');
  recheckDrafts('world/x.md');
  await wait(DRAFT_DELAY_MS);
  expect(ipc.calls).toBe(spent + 1);
  // The retries start afresh after a recheck.
  await wait(10 * 60_000);
  expect(ipc.calls).toBe(2 * spent);
  stop();
  recheckDrafts('world/x.md');
  await wait(60_000);
  expect(ipc.calls).toBe(2 * spent);
});

// AC: CE-35.2
test('a_recheck_asks_only_the_active_session_and_a_marked_tab_asks_when_it_becomes_active', async () => {
  ipc.answers = [SKIPPED];
  const keys = Array.from({ length: 10 }, (_, i) => `world/k${i}.md`);
  const stops = keys.map((key) => startDrafts({ key, path: key, view: fakeView('Synthetic.\n') }));
  // Every session spends its retries first.
  await wait(10 * 60_000);
  const spent = ipc.calls;
  recheckDrafts('world/k0.md');
  // Exactly one call: the active session's, after the pause.
  await wait(DRAFT_DELAY_MS);
  expect(ipc.calls).toBe(spent + 1);
  // Its retries run out again; no other session asks.
  await wait(10 * 60_000);
  const afterRecheck = ipc.calls;

  // A marked tab that becomes active asks once after the pause; a second activation does not.
  recheckIfStale('world/k3.md');
  recheckIfStale('world/k3.md');
  await wait(0);
  expect(ipc.calls).toBe(afterRecheck);
  await wait(DRAFT_DELAY_MS);
  expect(ipc.calls).toBe(afterRecheck + 1);
  await wait(10 * 60_000);
  const afterActivation = ipc.calls;
  recheckIfStale('world/k3.md');
  await wait(10 * 60_000);
  expect(ipc.calls).toBe(afterActivation);
  // The active session of the recheck was not marked.
  recheckIfStale('world/k0.md');
  await wait(10 * 60_000);
  expect(ipc.calls).toBe(afterActivation);
  for (const stop of stops) {
    stop();
  }
});
