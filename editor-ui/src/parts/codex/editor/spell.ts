// Spell check in the editor (spec §5.2): on for the content, with `lang="en"`, and off on what is
// no prose: raw attribute lines, raw callout titles, links, widget hosts (each widget sets it) and
// the front matter in Source mode. Which ranges those are comes from Rust (the draft's beats,
// callouts and links); the UI finds none of them itself. The ranges are mapped through later
// changes until a newer draft replaces them.

import { StateEffect, StateField, type EditorState, type Extension } from '@codemirror/state';
import { Decoration, EditorView, type DecorationSet } from '@codemirror/view';

import type { DraftView, Range } from '../../../lib/ipc/bindings';
import { frontField } from './front';

/** The ranges spell check leaves out: whole lines, and spans inside lines. */
export interface NoSpell {
  /** Ranges whose lines are left out: attribute lines, callout titles. */
  lines: readonly Range[];
  /** Spans left out: links. */
  marks: readonly Range[];
}

/** Sets the ranges spell check leaves out, in the current document's offsets. */
export const setNoSpell = StateEffect.define<NoSpell>();

/** The ranges of `draft` that spell check leaves out. */
export function noSpellOf(draft: DraftView): NoSpell {
  return {
    lines: [
      ...draft.beats.flatMap((beat) => beat.lines.map((line) => line.range)),
      ...draft.callouts.map((callout) => callout.head),
    ],
    marks: draft.links.map((link) => link.range),
  };
}

const lineOff = Decoration.line({ attributes: { spellcheck: 'false' } });
const markOff = Decoration.mark({ attributes: { spellcheck: 'false' }, class: 'cm-theos-nospell' });

/** The decorations of `ranges` in `state`; a range outside the document is left out. */
function decorationsOf(state: EditorState, ranges: NoSpell): DecorationSet {
  const { doc } = state;
  const inDoc = (r: Range): boolean => r.from >= 0 && r.from <= r.to && r.to <= doc.length;
  const starts = new Set<number>();
  for (const range of ranges.lines.filter(inDoc)) {
    for (let at = doc.lineAt(range.from).number; at <= doc.lineAt(range.to).number; at += 1) {
      starts.add(doc.line(at).from);
    }
  }
  return Decoration.set(
    [
      ...[...starts].map((from) => lineOff.range(from)),
      ...ranges.marks
        .filter((r) => inDoc(r) && r.to > r.from)
        .map((r) => markOff.range(r.from, r.to)),
    ],
    true,
  );
}

/** The no-spell decorations, mapped through changes. */
const noSpellField = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(set, tr) {
    let next = set.map(tr.changes);
    for (const effect of tr.effects) {
      if (effect.is(setNoSpell)) {
        next = decorationsOf(tr.state, effect.value);
      }
    }
    return next;
  },
  provide: (field) => EditorView.decorations.from(field),
});

/** Spell check on for the content and off on the ranges `setNoSpell` names. */
export const spellcheck: Extension = [
  EditorView.contentAttributes.of({ spellcheck: 'true', lang: 'en' }),
  noSpellField,
];

const frontLine = Decoration.line({ class: 'cm-theos-front', attributes: { spellcheck: 'false' } });

/** Source mode's front matter: its lines dimmed and out of spell check. */
export const frontLines: Extension = EditorView.decorations.compute([frontField, 'doc'], (state) => {
  const front = state.field(frontField, false) ?? null;
  if (front === null || front.range.to <= front.range.from) {
    return Decoration.none;
  }
  const { doc } = state;
  const first = doc.lineAt(Math.min(front.range.from, doc.length)).number;
  const last = doc.lineAt(Math.min(front.range.to, doc.length)).number;
  const lines = [];
  for (let at = first; at <= last; at += 1) {
    lines.push(frontLine.range(doc.line(at).from));
  }
  return Decoration.set(lines);
});
