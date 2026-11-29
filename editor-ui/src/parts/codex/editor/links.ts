// Link chips in Write mode (spec §4.1, §5.3): off the caret, each link of the last draft check is
// a `Decoration.replace` widget mounting P11's `LinkChip` with the target Rust resolved; a link the
// caret or a selection touches (its ends included) shows its raw `[[id|text]]`. Only a chip that is
// shown is an atomic range, so the caret steps onto a link's end, which turns it raw, and is never
// held behind a chip (P10's atomic chips changed, Jann). Mod+click on a link opens its target.
// Which text is a link is Rust's answer (`draftField`); the UI finds no link itself, so a link in
// code, which P02 does not count, gets no chip.

import { StateField, type EditorState, type Extension } from '@codemirror/state';
import { Decoration, EditorView, type DecorationSet } from '@codemirror/view';

import type { DraftLink } from '../../../lib/ipc/bindings';
import { modClick } from '../../../lib/keymap';
import type { RecordTarget } from '../../../lib/record-key';
import { app } from '../../../lib/state/app.svelte';
import LinkChip from '../LinkChip.svelte';
import { draftField } from './context';
import { frontOf } from './front';
import { mountSvelte } from './mount';

/** The class of a chip's widget host. */
const CHIP = 'cm-theos-chip';

/** The class of a link's text, raw or under its chip: what a Mod+click must hit. */
const LINK_TEXT = 'cm-theos-linktext';

const linkText = Decoration.mark({ class: LINK_TEXT });

/** The links of the draft in `state` that lie in the body and in the document. */
function bodyLinks(state: EditorState): DraftLink[] {
  const draft = state.field(draftField, false) ?? null;
  if (draft === null) {
    return [];
  }
  const front = frontOf(state);
  const length = state.doc.length;
  return draft.links.filter(
    ({ range }) =>
      range.from < range.to &&
      range.to <= length &&
      (front === null || range.from >= front.to),
  );
}

/** Whether a selection range of `state` touches `from`..`to`, its ends included. */
function touched(state: EditorState, from: number, to: number): boolean {
  return state.selection.ranges.some((range) => range.from <= to && range.to >= from);
}

/** The chips of `state`: one per link no selection touches. */
function chipsOf(state: EditorState): DecorationSet {
  return Decoration.set(
    bodyLinks(state)
      .filter(({ range }) => !touched(state, range.from, range.to))
      .map((link) =>
        Decoration.replace({
          widget: mountSvelte(
            LinkChip,
            { id: link.id, shown: link.shown, target: link.target },
            CHIP,
          ),
        }).range(link.range.from, link.range.to),
      ),
    true,
  );
}

/** The link of the last draft at `pos` in `state`, its ends included, or `null`. */
export function linkAt(state: EditorState, pos: number): DraftLink | null {
  return bodyLinks(state).find(({ range }) => range.from <= pos && pos <= range.to) ?? null;
}

/** Every body link's text marked, so a press can tell it hit a link and not the space beside it. */
const linkTexts = EditorView.decorations.compute([draftField, 'doc'], (state) =>
  Decoration.set(bodyLinks(state).map(({ range }) => linkText.range(range.from, range.to))),
);

/**
 * The link under a mouse press: the chip pressed, or the raw link whose text was hit. A press in
 * the empty space right of a line names no link, though the pointer's position is the line's end.
 */
function linkUnder(view: EditorView, event: MouseEvent): DraftLink | null {
  const hit = event.target instanceof Element ? event.target : null;
  const host = hit?.closest(`.${CHIP}`) ?? null;
  if (host !== null) {
    const from = view.posAtDOM(host);
    return bodyLinks(view.state).find(({ range }) => range.from === from) ?? null;
  }
  if ((hit?.closest(`.${LINK_TEXT}`) ?? null) === null) {
    return null;
  }
  const pos = view.posAtCoords({ x: event.clientX, y: event.clientY });
  return pos === null ? null : linkAt(view.state, pos);
}

/**
 * Link chips over the last draft's links; Mod+click on a link calls `open` with its target. A
 * dangling link has no target: its chip is the red one, and Mod+click on it is a plain click.
 */
export function linkChips(open: (target: RecordTarget) => void): Extension {
  const chips = StateField.define<DecorationSet>({
    create: chipsOf,
    update(set, tr) {
      const draftChanged = tr.startState.field(draftField, false) !== tr.state.field(draftField, false);
      return tr.docChanged || tr.selection !== undefined || draftChanged ? chipsOf(tr.state) : set;
    },
    provide: (field) => [
      EditorView.decorations.from(field),
      EditorView.atomicRanges.of((view) => view.state.field(field, false) ?? Decoration.none),
    ],
  });
  return [
    chips,
    linkTexts,
    EditorView.domEventHandlers({
      mousedown(event, view) {
        if (event.button !== 0 || !modClick(event, app.os)) {
          return false;
        }
        const target = linkUnder(view, event)?.target ?? null;
        if (target === null) {
          return false;
        }
        event.preventDefault();
        open(target);
        return true;
      },
    }),
  ];
}
