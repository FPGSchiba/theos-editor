// A record changed on disk (spec §5.8, §5.9, CE-34.2). The tab reads its file again with
// `record_open`: the same base as its own means the app's own save, and nothing happens; a clean
// tab takes the new text in one transaction kept out of the history, which then starts afresh; a
// dirty tab gets the merge offer (Merge, Compare, Keep mine), which this module also settles. A
// tab whose file was deleted on disk and comes back takes the file's base and saves as usual.

import { commands, type MergedView, type OpenedView } from '../../../lib/ipc/bindings';
import { call, failureText } from '../../../lib/ipc/client';
import { say } from '../../../lib/state/notice.svelte';
import { codexTabs } from '../tabs.svelte';
import { dropOffer, offerOf, putOffer, setCompare } from './offers.svelte';
import { saveSession, saveSettled, type SaveOutcome } from './save';
import { replaceDocument, type EditTarget } from './session.svelte';
import { resetHistory } from './setup';

/** The record's id as its tab shows it, else its path. */
function nameOf(s: EditTarget): string {
  return codexTabs.records.find((tab) => tab.key === s.key)?.id ?? s.path;
}

/** The reaction to a change on disk running for each tab, so two events read the file in turn. */
const running = new Map<string, Promise<void>>();

/**
 * Reacts to the file of `s` having changed on disk: reloads a clean tab, offers a merge for a dirty
 * one, and does nothing when the disk holds the tab's own base (its own save).
 */
export function onRecordChanged(s: EditTarget): Promise<void> {
  const before = running.get(s.key) ?? Promise.resolve();
  const next = before.then(() => react(s));
  running.set(s.key, next);
  void next.finally(() => {
    if (running.get(s.key) === next) {
      running.delete(s.key);
    }
  });
  return next;
}

/** One reaction of `s` to a change on disk. */
async function react(s: EditTarget): Promise<void> {
  // A save in flight sets the base the disk is compared with.
  await saveSettled(s.key);
  let theirs: OpenedView;
  try {
    theirs = await call(commands.recordOpen(s.path));
  } catch (failure) {
    if (s.view !== null) {
      say(`${nameOf(s)} could not be read again: ${failureText(failure)}`);
    }
    return;
  }
  await saveSettled(s.key);
  const view = s.view;
  if (view === null || theirs.base === s.base) {
    return;
  }
  if (s.deleted) {
    s.deleted = false;
    takeBase(s, theirs);
    say(`${nameOf(s)} is back on disk; save to write your version over it.`);
    return;
  }
  if (s.dirty) {
    putOffer(s.key, theirs);
    return;
  }
  takeBase(s, theirs);
  replaceDocument(view, theirs.text, { history: false });
  // The history's entries refer to text that no longer exists, as after a save.
  resetHistory(view);
  say(`${nameOf(s)} changed on disk and was reloaded.`);
}

/**
 * The tab takes the disk's version as its own: its base, its clean text and the base of the next
 * three-way merge. The buffer is dirty when it differs from that text.
 */
function takeBase(s: EditTarget, theirs: OpenedView): void {
  s.base = theirs.base;
  s.clean = theirs.text;
  s.mergeBase = theirs.text;
  s.dirty = s.view !== null && s.view.state.doc.toString() !== theirs.text;
}

/** Puts `text` into the buffer of `s` as one undoable step and settles its offer with `theirs`. */
function settle(s: EditTarget, theirs: OpenedView, text: string): void {
  const view = s.view;
  dropOffer(s.key);
  if (view === null) {
    return;
  }
  replaceDocument(view, text, { history: true });
  takeBase(s, theirs);
}

/**
 * Merge: `record_merge` of the merge base, the buffer and the disk's text. A clean merge replaces
 * the buffer as one undoable step, which stays dirty until saved; conflicts open the compare view
 * seeded with the merged text.
 */
export async function mergeOffer(s: EditTarget): Promise<void> {
  const offer = offerOf(s.key);
  const view = s.view;
  if (offer === undefined || view === null) {
    return;
  }
  const { theirs } = offer;
  const mine = view.state.doc.toString();
  let merged: MergedView;
  try {
    merged = await call(commands.recordMerge(s.mergeBase, mine, theirs.text));
  } catch (failure) {
    say(`${nameOf(s)} could not be merged: ${failureText(failure)}`);
    return;
  }
  if (offerOf(s.key)?.theirs !== theirs || s.view?.state.doc.toString() !== mine) {
    say(`${nameOf(s)} changed while it was merged. Try again.`);
    return;
  }
  if (merged.kind === 'conflicts') {
    setCompare(s.key, { mine, theirs: theirs.text, seed: merged.text });
    return;
  }
  settle(s, theirs, merged.text);
  say('Merged the change on disk; save to keep it.');
}

/** Compare: opens the compare view with the buffer and the disk's text. */
export function compareOffer(s: EditTarget): void {
  const offer = offerOf(s.key);
  if (offer !== undefined && s.view !== null) {
    setCompare(s.key, { mine: s.view.state.doc.toString(), theirs: offer.theirs.text });
  }
}

/** Done in the compare view: its left side goes into the buffer, and the tab takes the disk's base. */
export function finishCompare(s: EditTarget, text: string): void {
  const offer = offerOf(s.key);
  if (offer !== undefined) {
    settle(s, offer.theirs, text);
    say(`Took the compared text into ${nameOf(s)}; save to keep it.`);
  }
}

/** Cancel in the compare view: back to the offer, nothing changed. */
export function cancelCompare(s: EditTarget): void {
  setCompare(s.key, null);
}

/** Keep mine: the tab takes the disk's base and keeps its buffer; the next save overwrites the disk. */
export function keepMine(s: EditTarget): void {
  const offer = offerOf(s.key);
  if (offer === undefined) {
    return;
  }
  dropOffer(s.key);
  takeBase(s, offer.theirs);
  say(`Kept your version of ${nameOf(s)}; saving overwrites the version on disk.`);
}

/**
 * Saves `s`; a save P06 answers `Stale` (the file changed on disk and no watcher event said so
 * yet) starts the merge offer with the disk's version.
 */
export async function saveOrOffer(s: EditTarget): Promise<SaveOutcome> {
  const hadOffer = offerOf(s.key) !== undefined;
  const outcome = await saveSession(s);
  if (outcome === 'stale' && !hadOffer) {
    await onRecordChanged(s);
  }
  return outcome;
}
