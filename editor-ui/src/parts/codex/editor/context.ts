// The draft the editor holds (spec §5.5): the newest `DraftView` Rust answered for the text, with
// every range mapped through the typing since the check ran, so marks, no-spell ranges and the
// Validation panel's carets stay on their text between two drafts. Rust owns what a draft means;
// this module only moves its ranges.

import { ChangeSet, StateEffect, StateField, type Text } from '@codemirror/state';

import type { DraftView, Range as Range16 } from '../../../lib/ipc/bindings';

/** A draft whose ranges are in the offsets of the document `at`. */
export interface DraftAt {
  /** The draft, its ranges in the offsets of `at`. */
  draft: DraftView;
  /** The document the ranges are in; the field takes the draft only when this is the current one. */
  at: Text;
}

/** Sets the newest draft. */
export const setDraft = StateEffect.define<DraftAt>();

/** The newest draft, its ranges mapped to the current document; `null` before the first one. */
export const draftField = StateField.define<DraftView | null>({
  create: () => null,
  update(draft, tr) {
    for (const effect of tr.effects) {
      if (effect.is(setDraft) && effect.value.at.eq(tr.newDoc)) {
        return effect.value.draft;
      }
    }
    return draft === null || !tr.docChanged ? draft : mapDraft(draft, tr.changes);
  },
});

/**
 * `r` after `changes`; `null` when they deleted all of it. Text typed at either end stays outside
 * the range, and an empty range stays an empty range.
 */
export function mapRange(r: Range16, changes: ChangeSet): Range16 | null {
  if (r.to <= r.from) {
    const at = changes.mapPos(r.from, 1);
    return { from: at, to: at };
  }
  const from = changes.mapPos(r.from, 1);
  const to = changes.mapPos(r.to, -1);
  return to > from ? { from, to } : null;
}

/**
 * `draft` with its ranges mapped through `changes`. A finding or field whose text is gone loses
 * its range (the finding stays in the list); a link, beat line, callout or design note whose text
 * is gone is dropped.
 */
export function mapDraft(draft: DraftView, changes: ChangeSet): DraftView {
  return {
    ...draft,
    links: draft.links.flatMap((link) => {
      const range = mapRange(link.range, changes);
      return range === null ? [] : [{ ...link, range }];
    }),
    findings: draft.findings.map((finding) => ({
      ...finding,
      range: finding.range === null ? null : mapRange(finding.range, changes),
    })),
    fields: draft.fields.flatMap((field) => {
      const range = mapRange(field.range, changes);
      return range === null ? [] : [{ ...field, range }];
    }),
    callouts: draft.callouts.flatMap((callout) => {
      const range = mapRange(callout.range, changes);
      const head = mapRange(callout.head, changes);
      return range === null || head === null ? [] : [{ ...callout, range, head }];
    }),
    design_notes: draft.design_notes.flatMap((note) => {
      const range = mapRange(note, changes);
      return range === null ? [] : [range];
    }),
    beats: draft.beats.flatMap((beat) => {
      const heading = mapRange(beat.heading, changes);
      if (heading === null) {
        return [];
      }
      const lines = beat.lines.flatMap((line) => {
        const range = mapRange(line.range, changes);
        return range === null ? [] : [{ ...line, range }];
      });
      return [{ ...beat, heading, lines }];
    }),
    front: draft.front === null ? null : mapRange(draft.front, changes),
  };
}

/**
 * Which answer of `record_draft` may still be applied. Each call takes a sequence number and
 * collects the changes made since it started; an answer older than the newest one applied is
 * dropped, and an accepted answer comes back with those changes so its ranges can be mapped.
 */
export class DraftTracker {
  private seq = 0;
  private applied = 0;
  private readonly open = new Map<number, ChangeSet>();

  /** Starts a call on a document of `length` code units; returns its sequence number. */
  begin(length: number): number {
    this.seq += 1;
    this.open.set(this.seq, ChangeSet.empty(length));
    return this.seq;
  }

  /** Records `changes`, made to the document since the last one, for every call in flight. */
  note(changes: ChangeSet): void {
    for (const [seq, since] of this.open) {
      this.open.set(seq, since.compose(changes));
    }
  }

  /** The changes since call `seq` when its answer may be applied; `null` when it must be dropped. */
  accept(seq: number): ChangeSet | null {
    const since = this.open.get(seq);
    this.open.delete(seq);
    if (since === undefined || seq < this.applied) {
      return null;
    }
    this.applied = seq;
    return since;
  }

  /** Forgets a call that got no usable answer (it failed or was skipped). */
  drop(seq: number): void {
    this.open.delete(seq);
  }
}
