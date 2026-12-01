// A decoration field over the draft's regions that is raw where a selection touches them (spec
// §5.3: the beat field rescans only what changed). It rebuilds from the draft only when a new
// draft arrives or the regions a selection touches change. A selection that moves within the same
// regions keeps the set as it is, and an edit maps the set through its changes, so unchanged
// widgets are neither rebuilt nor remounted.

import { StateField, type EditorState, type Transaction } from '@codemirror/state';
import { EditorView, type DecorationSet } from '@codemirror/view';

import { setDraft } from './context';

/** The set and the key of the regions shown raw when it was built. */
interface Raw {
  set: DecorationSet;
  key: string;
}

/** Whether a selection range of `state` touches a line of `from`..`to` (P10's raw lines). */
export function touchedLines(state: EditorState, from: number, to: number): boolean {
  const { doc } = state;
  return state.selection.ranges.some(
    (r) => doc.lineAt(r.from).from <= to && doc.lineAt(r.to).to >= from,
  );
}

/** The key of `regions` in `state`: their count and the ones a selection touches. */
export function rawKey(
  state: EditorState,
  regions: ReadonlyArray<{ from: number; to: number }>,
): string {
  const touched = regions.flatMap((r, at) => (touchedLines(state, r.from, r.to) ? [at] : []));
  return `${regions.length}:${touched.join(',')}`;
}

/**
 * A field of the decorations `build` makes, rebuilt only on a new draft or a new `key` (which
 * regions a selection touches), else kept or mapped through the edit.
 */
export function rawField(
  build: (state: EditorState) => DecorationSet,
  key: (state: EditorState) => string,
): StateField<Raw> {
  const fresh = (state: EditorState): Raw => ({ set: build(state), key: key(state) });
  return StateField.define<Raw>({
    create: fresh,
    update(raw, tr: Transaction) {
      if (tr.effects.some((effect) => effect.is(setDraft))) {
        return fresh(tr.state);
      }
      if (!tr.docChanged && tr.selection === undefined) {
        return raw;
      }
      const now = key(tr.state);
      if (now !== raw.key) {
        return fresh(tr.state);
      }
      return tr.docChanged ? { set: raw.set.map(tr.changes), key: now } : raw;
    },
    provide: (field) => EditorView.decorations.from(field, (raw) => raw.set),
  });
}
