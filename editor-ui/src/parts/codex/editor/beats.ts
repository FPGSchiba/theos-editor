// Beats in Write mode (spec §5.3): off the caret, each attribute line of a beat (`at:: [[id]]`) is a
// block widget mounting P11's `BeatRow` with the value Rust built for it; a line the caret or a
// selection touches shows raw. The lines come from Rust's beat regions (`draftField.beats`), so
// the UI scans no text: a change rebuilds the set from the draft's mapped ranges, and a row whose
// key and value did not change keeps its mounted component (the widgets' `eq`). Mod+click on a
// chip in a row opens its record; a plain click puts the caret on the line, which then shows raw.

import { StateField, type EditorState, type Extension } from '@codemirror/state';
import { Decoration, EditorView, type DecorationSet } from '@codemirror/view';

import type { BeatLine, RecordRef, ViewInline } from '../../../lib/ipc/bindings';
import { modClick } from '../../../lib/keymap';
import type { RecordTarget } from '../../../lib/record-key';
import { app } from '../../../lib/state/app.svelte';
import BeatRow from '../BeatRow.svelte';
import { draftField } from './context';
import { mountSvelte } from './mount';

/** The class of a row's widget host. */
const ROW = 'cm-theos-beat';

/** The beat lines of the draft in `state` that lie in the document, in order. */
function beatLines(state: EditorState): BeatLine[] {
  const draft = state.field(draftField, false) ?? null;
  const length = state.doc.length;
  return (draft?.beats ?? [])
    .flatMap((beat) => beat.lines)
    .filter(({ range }) => range.from < range.to && range.to <= length);
}

/** Whether a selection range of `state` touches a line of `from`..`to`. */
function touchedLines(state: EditorState, from: number, to: number): boolean {
  const { doc } = state;
  return state.selection.ranges.some(
    (r) => doc.lineAt(r.from).from <= to && doc.lineAt(r.to).to >= from,
  );
}

/** The rows of `state`: one block widget per beat line no selection touches. */
function rowsOf(state: EditorState): DecorationSet {
  return Decoration.set(
    beatLines(state)
      .filter(({ range }) => !touchedLines(state, range.from, range.to))
      .map(({ range, key, value }) =>
        Decoration.replace({
          widget: mountSvelte(BeatRow, { key, value }, `${ROW} tu-beat`),
          block: true,
        }).range(range.from, range.to),
      ),
  );
}

/** The link targets of `inlines` in the order their chips draw; `null` for a dangling link. */
function targetsOf(inlines: readonly ViewInline[]): Array<RecordRef | null> {
  return inlines.flatMap((inline) => {
    if (inline.type === 'link') {
      return [inline.target];
    }
    return inline.type === 'emphasis' || inline.type === 'strong' ? targetsOf(inline.inlines) : [];
  });
}

/** The record of the chip a press hit in a row, or `null`. */
function chipUnder(view: EditorView, event: MouseEvent): RecordRef | null {
  const hit = event.target instanceof Element ? event.target : null;
  const host = hit?.closest(`.${ROW}`) ?? null;
  const chip = hit?.closest('.tu-link') ?? null;
  if (host === null || chip === null) {
    return null;
  }
  const from = view.posAtDOM(host);
  const row = beatLines(view.state).find(({ range }) => range.from === from);
  const at = Array.from(host.querySelectorAll('.tu-link')).indexOf(chip);
  return row === undefined ? null : (targetsOf(row.value)[at] ?? null);
}

/** Beat rows over the last draft's beat lines; Mod+click on a row's chip calls `open`. */
export function beats(open: (target: RecordTarget) => void): Extension {
  const rows = StateField.define<DecorationSet>({
    create: rowsOf,
    update(set, tr) {
      const draftChanged =
        tr.startState.field(draftField, false) !== tr.state.field(draftField, false);
      return tr.docChanged || tr.selection !== undefined || draftChanged ? rowsOf(tr.state) : set;
    },
    provide: (field) => EditorView.decorations.from(field),
  });
  return [
    rows,
    EditorView.domEventHandlers({
      mousedown(event, view) {
        if (event.button !== 0 || !modClick(event, app.os)) {
          return false;
        }
        const target = chipUnder(view, event);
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
