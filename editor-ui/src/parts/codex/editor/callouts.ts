// Write mode's callouts (spec §5.3): each line of a callout carries the callout's look through a
// line decoration, and off the caret its head line is a widget. A voice block's lines take the
// in-world type (`iw-body` on the `panel-inworld` ground, as P11's `VoiceBlock`), and its head
// mounts `VoiceHead`. A design callout, a note and a callout of another type take the remark's
// look (`ms-meta` in `textDim` on `panel`, a dashed edge, as P11's `Callout`), and their head
// mounts `CalloutHead` ("Design note" for a design remark). A `Design note:` paragraph takes the
// design callout's look, also inside a voice block. Which lines are callouts and design notes is
// Rust's answer (`draftField`): the UI finds none itself. A head line the caret or a selection
// touches shows raw, its links as chips while the caret is not on them.

import { StateField, type EditorState, type Extension, type Range } from '@codemirror/state';
import { Decoration, EditorView, type DecorationSet } from '@codemirror/view';

import type { Callout, DraftView } from '../../../lib/ipc/bindings';
import CalloutHead from '../CalloutHead.svelte';
import VoiceHead from '../VoiceHead.svelte';
import { draftField } from './context';
import { mountSvelte } from './mount';

/** The class of a head widget's host. */
const HEAD = 'cm-theos-callout-head';

/** The look of a callout's lines, by type; other types look like a note. */
const LOOK: Record<string, string> = {
  voice: 'cm-theos-voice iw-body',
  design: 'cm-theos-designnote ms-meta',
  note: 'cm-theos-note ms-meta',
};

/** The look of a `Design note:` paragraph's lines. */
const DESIGN_NOTE = LOOK.design ?? '';

/** Whether `callout`'s head line becomes a widget off the caret (a malformed voice title stays raw). */
export function hasHeadWidget(callout: Callout): boolean {
  return callout.name !== 'voice' || callout.voice !== null;
}

/** The draft's callouts of `state` that lie in the document, or none. */
export function calloutsOf(state: EditorState): Callout[] {
  const draft: DraftView | null = state.field(draftField, false) ?? null;
  const length = state.doc.length;
  return (draft?.callouts ?? []).filter(
    ({ range, head }) => range.to <= length && head.from <= head.to && head.to <= length,
  );
}

/** Whether a selection range of `state` touches a line of `from`..`to` (P10's raw lines). */
function touchedLines(state: EditorState, from: number, to: number): boolean {
  const { doc } = state;
  return state.selection.ranges.some(
    (r) => doc.lineAt(r.from).from <= to && doc.lineAt(r.to).to >= from,
  );
}

/** The numbers of the lines of `from`..`to` in `state`. */
function lineNumbers(state: EditorState, from: number, to: number): number[] {
  const { doc } = state;
  const first = doc.lineAt(from).number;
  const last = doc.lineAt(to).number;
  return Array.from({ length: last - first + 1 }, (_, at) => first + at);
}

/** The head widget of `callout`. */
function headWidget(callout: Callout): Decoration {
  const widget =
    callout.voice === null
      ? mountSvelte(CalloutHead, { name: callout.name, state: callout.state }, HEAD)
      : mountSvelte(
          VoiceHead,
          { speaker: callout.voice.speaker, beliefs: callout.voice.beliefs, tier: callout.voice.tier },
          HEAD,
        );
  return Decoration.replace({ widget });
}

/** A line of a block of `look`: its edges on the first and the last line. */
function blockLine(look: string, first: boolean, last: boolean, name: string | null): Decoration {
  const classes = ['cm-theos-callout', look];
  if (first) {
    classes.push('cm-theos-callout-first');
  }
  if (last) {
    classes.push('cm-theos-callout-last');
  }
  return Decoration.line({
    class: classes.join(' '),
    attributes: name === null ? {} : { 'data-callout': name },
  });
}

/** The decorations of `state`: callout lines, design-note lines and head widgets. */
function decorationsOf(state: EditorState): DecorationSet {
  const { doc } = state;
  const found: Array<Range<Decoration>> = [];
  const notes = new Set<number>();
  const length = doc.length;
  for (const note of state.field(draftField, false)?.design_notes ?? []) {
    if (note.to > length) {
      continue;
    }
    const numbers = lineNumbers(state, note.from, note.to);
    numbers.forEach((number, at) => {
      notes.add(number);
      found.push(
        blockLine(DESIGN_NOTE, at === 0, at === numbers.length - 1, null).range(doc.line(number).from),
      );
    });
  }
  for (const callout of calloutsOf(state)) {
    const look = LOOK[callout.name] ?? LOOK.note ?? '';
    const numbers = lineNumbers(state, callout.range.from, callout.range.to);
    numbers.forEach((number, at) => {
      // A `Design note:` paragraph inside the callout keeps the design note's look.
      if (!notes.has(number)) {
        found.push(
          blockLine(look, at === 0, at === numbers.length - 1, callout.name).range(doc.line(number).from),
        );
      }
    });
    const { head } = callout;
    if (hasHeadWidget(callout) && head.from < head.to && !touchedLines(state, head.from, head.to)) {
      found.push(headWidget(callout).range(head.from, head.to));
    }
  }
  return Decoration.set(found, true);
}

/** The look of callout lines and heads, from the design tokens only. */
const look = EditorView.baseTheme({
  [`.${HEAD}`]: { display: 'inline-block', width: '100%', verticalAlign: 'top', whiteSpace: 'normal' },
  '.cm-line.cm-theos-voice': {
    boxSizing: 'border-box',
    maxWidth: 'calc(var(--measure-inworld) + var(--sp-48))',
    padding: '0 var(--sp-20)',
    background: 'var(--panel-inworld)',
    borderStyle: 'solid',
    borderColor: 'var(--line-inworld)',
    borderWidth: '0 1px',
    color: 'var(--ink-inworld)',
  },
  '.cm-line.cm-theos-voice.cm-theos-callout-first': {
    paddingTop: 'var(--sp-14)',
    borderTopWidth: '1px',
    borderTopLeftRadius: 'var(--radius-manuscript)',
    borderTopRightRadius: 'var(--radius-manuscript)',
  },
  '.cm-line.cm-theos-voice.cm-theos-callout-last': {
    paddingBottom: 'var(--sp-16)',
    borderBottomWidth: '1px',
    borderBottomLeftRadius: 'var(--radius-manuscript)',
    borderBottomRightRadius: 'var(--radius-manuscript)',
  },
  '.cm-line.cm-theos-designnote, .cm-line.cm-theos-note': {
    boxSizing: 'border-box',
    maxWidth: 'var(--measure-prose)',
    padding: '0 var(--sp-12)',
    background: 'var(--panel)',
    borderStyle: 'dashed',
    borderColor: 'var(--border)',
    borderWidth: '0 1px',
    color: 'var(--textDim)',
  },
  '.cm-line.cm-theos-designnote.cm-theos-callout-first, .cm-line.cm-theos-note.cm-theos-callout-first': {
    paddingTop: 'var(--sp-8)',
    borderTopWidth: '1px',
  },
  '.cm-line.cm-theos-designnote.cm-theos-callout-last, .cm-line.cm-theos-note.cm-theos-callout-last': {
    paddingBottom: 'var(--sp-8)',
    borderBottomWidth: '1px',
  },
});

/** Callout lines with their look and head widgets, from the last draft. */
export function callouts(): Extension {
  const field = StateField.define<DecorationSet>({
    create: decorationsOf,
    update(set, tr) {
      const draftChanged =
        tr.startState.field(draftField, false) !== tr.state.field(draftField, false);
      return tr.docChanged || tr.selection !== undefined || draftChanged ? decorationsOf(tr.state) : set;
    },
    provide: (f) => EditorView.decorations.from(f),
  });
  return [field, look];
}
