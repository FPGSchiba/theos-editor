// Saving a record tab (spec §5.7, CE-34.1): the document as it is goes to `record_save`, which
// runs P06's `Write` against the tab's base. Saved: the tab takes the new base and the text as its
// clean text and merge base, the history starts afresh (so the next undo is the command undo), and
// Validation shows the record's findings after the write; the tab's page loads again, since P06
// indexed the write and no sync will list the file (Read mode, header and title), and so do the
// other open tabs' pages and drafts, whose links the write may change. Rejected: nothing is written, the
// blocking findings join the draft's (Validation and the inline marks), and the buffer keeps its
// history. Stale and deleted say so; the merge offer for a stale save is the caller's (§5.9). An
// unchanged buffer saves nothing. A session has one save in flight: a save asked for meanwhile
// waits for it and then sends what is still unsaved against the new base, never the old one.

import {
  commands,
  type DraftFinding,
  type Finding,
  type SavedView,
} from '../../../lib/ipc/bindings';
import { call, failureText, IpcFailure } from '../../../lib/ipc/client';
import { say } from '../../../lib/state/notice.svelte';
import { pageOf } from '../pages.svelte';
import { reloadAfterWrite } from '../reload';
import { codexTabs } from '../tabs.svelte';
import { draftField, setDraft } from './context';
import { offerOf, offerText } from './offers.svelte';
import type { DocumentView, EditTarget } from './session.svelte';
import { resetHistory } from './setup';

/** How a save ended; `failed` is a failure of another kind, which the status bar names. */
export type SaveOutcome = 'saved' | 'rejected' | 'stale' | 'deleted' | 'unchanged' | 'failed';

/** Whether `outcome` leaves nothing unsaved (a save asked for meanwhile can find it saved). */
export function isSaved(outcome: SaveOutcome): boolean {
  return outcome === 'saved' || outcome === 'unchanged';
}

/** The record's id as its tab shows it (the dialog uses the same), else its path. */
function nameOf(s: EditTarget): string {
  return codexTabs.records.find((tab) => tab.key === s.key)?.id ?? s.path;
}

/** The save in flight of each session, by tab key. */
const inFlight = new Map<string, Promise<SaveOutcome>>();

/**
 * Resolves once no save of the tab `key` is in flight, so a change on disk is compared with the
 * base the save gave back, never with the one before it.
 */
export async function saveSettled(key: string): Promise<void> {
  for (let pending = inFlight.get(key); pending !== undefined; pending = inFlight.get(key)) {
    await pending.catch(() => undefined);
    if (inFlight.get(key) === pending) {
      return;
    }
  }
}

/** `count` and `noun`, with the noun's plural from two on. */
function counted(count: number, noun: string): string {
  return `${count} ${noun}${count === 1 ? '' : 's'}`;
}

/**
 * Saves the document of `s` with `record_save`. While a save of `s` is in flight, this one waits
 * for it and then saves what is still unsaved, with the base that save gave back.
 */
export function saveSession(s: EditTarget): Promise<SaveOutcome> {
  const pending = inFlight.get(s.key);
  const run = (): Promise<SaveOutcome> => saveOnce(s);
  const next = pending === undefined ? run() : pending.then(run, run);
  inFlight.set(s.key, next);
  void next.finally(() => {
    // The tab's key may have changed meanwhile (its file moved, `moveSave`).
    for (const [at, entry] of inFlight) {
      if (entry === next) {
        inFlight.delete(at);
      }
    }
  });
  return next;
}

/** Moves the save in flight of the tab `from` to the tab's new key `to` (its file moved). */
export function moveSave(from: string, to: string): void {
  const entry = inFlight.get(from);
  if (entry !== undefined) {
    inFlight.delete(from);
    inFlight.set(to, entry);
  }
}

/** One save of the document of `s`. */
async function saveOnce(s: EditTarget): Promise<SaveOutcome> {
  const view = s.view;
  if (view === null) {
    return 'unchanged';
  }
  const id = nameOf(s);
  if (s.deleted) {
    say(`${id} was deleted on disk, so it cannot be saved. Restore the file to save it.`);
    return 'deleted';
  }
  // Until the merge offer is settled, Save only repeats it: P06 would answer `Stale` (spec §5.9).
  if (offerOf(s.key) !== undefined) {
    say(offerText(id));
    return 'stale';
  }
  const doc = view.state.doc;
  const text = doc.toString();
  if (text === s.clean) {
    return 'unchanged';
  }
  let saved: SavedView;
  try {
    saved = await call(commands.recordSave(s.path, s.base, text));
  } catch (failure) {
    return refused(s, view, failure);
  }
  s.base = saved.base;
  s.clean = text;
  s.mergeBase = text;
  // Keys typed while the save ran stay undoable: the history starts afresh only when the document
  // is the text that was written.
  if (s.view === view && view.state.doc.eq(doc)) {
    resetHistory(view);
  }
  s.dirty = !view.state.doc.eq(doc);
  await reloadAfterWrite(s.key);
  const page = pageOf(s.key);
  if (page !== null) {
    page.findings = saved.findings;
  }
  // The first save of a CRLF record wrote LF line ends (spec §5.11); later saves have nothing to say.
  say(savedText(id, saved.introduced, s.wasCrlf));
  s.wasCrlf = false;
  return 'saved';
}

/**
 * The status bar's text after a save, naming the warnings it introduced, and saying so when the
 * save wrote a CRLF file with LF line ends (`lf`).
 */
function savedText(id: string, introduced: readonly Finding[], lf: boolean): string {
  const first = introduced[0];
  const parts = [`Saved ${id}`];
  if (first !== undefined) {
    parts.push(`${counted(introduced.length, 'new warning')}: ${first.message}`);
  }
  if (lf) {
    parts.push('saved with LF line ends');
  }
  return parts.length === 1 ? `Saved ${id}.` : parts.join(' · ');
}

/** What a refused save does: says why, and keeps a rejected save's findings in the draft. */
function refused(s: EditTarget, view: DocumentView, failure: unknown): SaveOutcome {
  const id = nameOf(s);
  if (!(failure instanceof IpcFailure)) {
    say(`${id} was not saved: ${failureText(failure)}`);
    return 'failed';
  }
  switch (failure.kind) {
    case 'rejected': {
      const blocking = failure.findings ?? [];
      addToDraft(view, blocking);
      say(`Not saved: ${counted(blocking.length, 'error')} this change adds`);
      return 'rejected';
    }
    case 'stale':
      say(`${id} changed on disk since it was opened, so it was not saved.`);
      return 'stale';
    case 'deleted':
      s.deleted = true;
      say(`${id} was deleted on disk, so it cannot be saved. Restore the file to save it.`);
      return 'deleted';
    default:
      say(`${id} was not saved: ${failure.message}`);
      return 'failed';
  }
}

/**
 * Adds the blocking findings of a rejected save to the editor's draft, each one the draft does not
 * list yet (same rule and message) as a finding on the whole record, so Validation lists it.
 */
function addToDraft(view: DocumentView, blocking: readonly Finding[]): void {
  const draft = view.state.field(draftField, false);
  if (draft === undefined || draft === null) {
    return;
  }
  const known = new Set(draft.findings.map((f) => `${f.rule}\n${f.message}`));
  const added: DraftFinding[] = blocking
    .filter((f) => !known.has(`${f.rule}\n${f.message}`))
    .map((f) => ({ rule: f.rule, severity: f.severity, message: f.message, range: null }));
  if (added.length === 0) {
    return;
  }
  const findings = [...added, ...draft.findings];
  view.dispatch({ effects: setDraft.of({ draft: { ...draft, findings }, at: view.state.doc }) });
}
