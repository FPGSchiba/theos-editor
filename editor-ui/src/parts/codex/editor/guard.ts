// The front-matter guard (spec §5.2, decision 0001): a `transactionFilter`, because a
// `changeFilter` lets an insertion at offset 0 through and loses the text of a select-all and type.
// The author's changes never alter a byte from the front matter's start to the body's start:
// - a change inside is dropped;
// - a change that crosses into the body, or an insertion at the front matter's start, starts at the
//   body instead;
// - a front matter that ends the file gets a line break in front of what is typed behind it, so
//   the closing fence keeps its line.
// Panel patches and reloads carry `passGuard` and pass. Undo and redo pass too: history holds only
// changes that passed, so they reach the front matter only to take back or redo a panel patch.

import {
  Annotation,
  ChangeSet,
  EditorSelection,
  EditorState,
  Text,
  Transaction,
  type AnnotationType,
  type ChangeSpec,
  type Extension,
} from '@codemirror/state';

import type { Range } from '../../../lib/ipc/bindings';
import { bodyStartOf } from './front';

/** Marks a transaction that may change the front matter: a panel patch, a reload, a merge. */
export const passGuard: AnnotationType<boolean> = Annotation.define<boolean>();

/** The changes of `tr` kept clear of `from`..`body`, or `null` when none had to move. */
function guarded(tr: Transaction, from: number, body: number): ChangeSpec[] | null {
  const { doc } = tr.startState;
  const open = body === doc.length && body > 0 && doc.sliceString(body - 1, body) !== '\n';
  const kept: ChangeSpec[] = [];
  let moved = false;
  tr.changes.iterChanges((a, b, _fromB, _toB, insert) => {
    if (b < from || a >= body) {
      if (open && a === body) {
        moved = true;
        kept.push({ from: a, to: b, insert: Text.of(['', '']).append(insert) });
      } else {
        kept.push({ from: a, to: b, insert });
      }
      return;
    }
    moved = true;
    if (b > body) {
      kept.push({ from: body, to: b, insert });
    } else if (a === b && a === from) {
      kept.push({ from: body, to: body, insert: open ? Text.of(['', '']).append(insert) : insert });
    }
  });
  return moved ? kept : null;
}

/**
 * The start selection mapped through the kept `changes`: each range goes behind what was typed at
 * it, and a range with an end inside `from`..`body` becomes a caret at the body (behind what was
 * typed there).
 */
function selectionAfter(
  start: EditorSelection,
  changes: ChangeSet,
  from: number,
  body: number,
): EditorSelection {
  const inside = (pos: number): boolean => pos >= from && pos < body;
  const atBody = changes.mapPos(body, 1);
  return EditorSelection.create(
    start.ranges.map((range) =>
      inside(range.anchor) || inside(range.head)
        ? EditorSelection.cursor(atBody)
        : EditorSelection.range(changes.mapPos(range.anchor, 1), changes.mapPos(range.head, 1)),
    ),
    start.mainIndex,
  );
}

/** What CodeMirror keeps of a transaction's annotations; the list itself has no public type. */
interface Annotated {
  annotations?: readonly Annotation<unknown>[];
}

/**
 * Every annotation of `tr`, so a moved change keeps them all (user event, history, time, and the
 * annotations of later tasks). CodeMirror keeps them in the transaction's `annotations` list, which
 * its typings mark internal; without it, the user event and the history flag are carried.
 */
function annotationsOf(tr: Transaction): readonly Annotation<unknown>[] {
  const all = (tr as unknown as Annotated).annotations;
  if (all !== undefined) {
    return all;
  }
  const userEvent = tr.annotation(Transaction.userEvent);
  return [
    ...(userEvent === undefined ? [] : [Transaction.userEvent.of(userEvent)]),
    Transaction.addToHistory.of(tr.annotation(Transaction.addToHistory) ?? true),
  ];
}

/** Whether `tr` is an undo or a redo, which only replays changes that passed the guard. */
function isHistory(tr: Transaction): boolean {
  return tr.isUserEvent('undo') || tr.isUserEvent('redo');
}

/**
 * The guard over the front matter that `front` names in the transaction's start state (`null`:
 * no front matter, no guard).
 */
export function frontGuard(front: () => Range | null): Extension {
  return EditorState.transactionFilter.of((tr) => {
    const range = front();
    if (range === null || !tr.docChanged || tr.annotation(passGuard) === true || isHistory(tr)) {
      return tr;
    }
    const { doc } = tr.startState;
    const body = bodyStartOf(doc, range);
    const kept = guarded(tr, range.from, body);
    if (kept === null) {
      return tr;
    }
    if (kept.length === 0) {
      // Nothing is left to change: the caret stays where it was.
      return { effects: tr.effects };
    }
    const changes = ChangeSet.of(kept, doc.length);
    return {
      changes,
      selection: selectionAfter(tr.startState.selection, changes, range.from, body),
      effects: tr.effects,
      scrollIntoView: tr.scrollIntoView,
      annotations: annotationsOf(tr),
    };
  });
}
