// The draft client (spec §5.5): `record_draft` once when a session opens and 300 ms after the last
// change, the newest answer held in the editor's `draftField` with its ranges mapped through the
// typing that came after the call, and handed to the front matter and to spell check. The newest
// draft of each session is also kept here, reactive, for Read mode and the Validation panel. A
// check that is skipped (the workspace was busy) or that fails asks again, a few times with a
// growing pause, unless a change already asked for a newer check. A neighbouring record that
// changed (a sync, a save, a command step) can change this text's findings and links without
// changing the text, so `recheckDrafts` asks the active session again after the pause, which also
// starts its retries afresh, and marks every other session to ask when its tab becomes active
// (`recheckIfStale`, ruling R51): only the active tab's draft is shown, and asking all at once
// would make them contend for the workspace and retry in lockstep.

import { StateEffect } from '@codemirror/state';
import { EditorView } from '@codemirror/view';

import { commands, type DraftView } from '../../../lib/ipc/bindings';
import { call } from '../../../lib/ipc/client';
import { DraftTracker, draftField, mapDraft, setDraft } from './context';
import { setFront } from './front';
import { noSpellOf, setNoSpell } from './spell';

/** How long typing pauses before the text is checked. */
export const DRAFT_DELAY_MS = 300;

/** How often a skipped or failed check asks again before it waits for the next change. */
export const DRAFT_RETRIES = 6;

/** The newest draft of each session by tab key, ranges in the current document's offsets. */
const drafts = $state<Record<string, DraftView | null>>({});

/** What asks each running session's draft again, by tab key. */
const rechecks: Record<string, () => void> = {};

/** The running sessions whose draft is to be asked again when their tab becomes active. */
const stale: Record<string, true> = {};

/**
 * A neighbouring record changed: asks the draft of the session `active` (the active tab's) again
 * after the pause, as a change of its text would, its retries afresh, and marks every other
 * running session to ask when its tab becomes active (`recheckIfStale`).
 */
export function recheckDrafts(active: string | null): void {
  for (const [key, recheck] of Object.entries(rechecks)) {
    if (key === active) {
      recheck();
    } else {
      stale[key] = true;
    }
  }
}

/** The tab `key` became active: asks its session's draft again after the pause if it is marked. */
export function recheckIfStale(key: string): void {
  if (stale[key] === true) {
    rechecks[key]?.();
  }
}

/** The newest draft of the session `key`, or `null` when it has none. */
export function draftOf(key: string): DraftView | null {
  return drafts[key] ?? null;
}

/** Moves the newest draft of the session `from` to the session's new key `to` (its file moved). */
export function moveDraft(from: string, to: string): void {
  if (from !== to && Object.hasOwn(drafts, from)) {
    drafts[to] = drafts[from] ?? null;
    delete drafts[from];
  }
}

/** What `startDrafts` needs of a session. */
export interface DraftSession {
  /** The tab's key. */
  key: string;
  /** The record's file, project-relative. */
  path: string;
  /** The session's editor. */
  view: EditorView | null;
}

/**
 * Starts checking the text of `session`: once now and after every pause in typing. Returns the
 * function that stops it, which the session calls when it closes.
 */
export function startDrafts(session: DraftSession): () => void {
  const view = session.view;
  if (view === null) {
    return () => undefined;
  }
  const tracker = new DraftTracker();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let stopped = false;
  /** The retries since the last answer or change. */
  let retries = 0;

  const run = async (): Promise<void> => {
    timer = undefined;
    const text = view.state.doc.toString();
    const seq = tracker.begin(text.length);
    let draft: DraftView | null = null;
    try {
      draft = await call(commands.recordDraft(session.path, text));
    } catch {
      // A failed check keeps the old draft and asks again, like a skipped one.
    }
    if (draft === null) {
      tracker.drop(seq);
      // Asks again unless the session stopped, a change already asked, or the retries ran out.
      if (!stopped && timer === undefined && retries < DRAFT_RETRIES) {
        retries += 1;
        timer = setTimeout(() => void run(), DRAFT_DELAY_MS * 2 ** retries);
      }
      return;
    }
    retries = 0;
    const since = tracker.accept(seq);
    if (stopped || since === null) {
      return;
    }
    const mapped = mapDraft(draft, since);
    view.dispatch({
      effects: [
        setDraft.of({ draft: mapped, at: view.state.doc }),
        setNoSpell.of(noSpellOf(mapped)),
        setFront.of(
          mapped.front === null ? null : { range: mapped.front, fields: mapped.fields.length },
        ),
      ],
    });
  };

  const { key } = session;
  /** Asks again after the pause, with the retries afresh (a change, or a recheck). */
  const askAfterPause = (): void => {
    delete stale[key];
    retries = 0;
    clearTimeout(timer);
    timer = setTimeout(() => void run(), DRAFT_DELAY_MS);
  };

  view.dispatch({
    effects: StateEffect.appendConfig.of(
      EditorView.updateListener.of((update) => {
        if (stopped) {
          return;
        }
        if (update.docChanged) {
          tracker.note(update.changes);
          askAfterPause();
        }
        if (update.docChanged || update.startState.field(draftField) !== update.state.field(draftField)) {
          drafts[session.key] = update.state.field(draftField);
        }
      }),
    ),
  });
  rechecks[key] = askAfterPause;
  void run();
  return () => {
    stopped = true;
    clearTimeout(timer);
    delete drafts[key];
    if (rechecks[key] === askAfterPause) {
      delete rechecks[key];
      delete stale[key];
    }
  };
}
