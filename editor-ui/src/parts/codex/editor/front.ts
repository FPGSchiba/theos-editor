// Where the front matter is (spec §5.2): the range P02 gives at open (`OpenedView.front`) and, from
// Task 10 on, with each draft (`Draft.front`), mapped through every later change. The UI never
// looks for `---` itself; a text without a range (a broken record) has no front matter here.

import { StateEffect, StateField, type EditorState, type Text } from '@codemirror/state';

import type { Range } from '../../../lib/ipc/bindings';

/** The front matter as P02 found it: `---` to `---`, without the line break after it. */
export interface FrontInfo {
  /** Its range in UTF-16 code units of the document. */
  range: Range;
  /** How many fields it has, once a draft said so (Task 10); `null` until then. */
  fields: number | null;
}

/** Sets the front matter, from an open or a draft. */
export const setFront = StateEffect.define<FrontInfo | null>();

/** The front matter of the document, mapped through the changes since P02 named it. */
export const frontField = StateField.define<FrontInfo | null>({
  create: () => null,
  update(front, tr) {
    for (const effect of tr.effects) {
      if (effect.is(setFront)) {
        return effect.value;
      }
    }
    if (front === null || !tr.docChanged) {
      return front;
    }
    // Text typed at the closing fence's end (a record that is only front matter) stays outside.
    const from = tr.changes.mapPos(front.range.from, -1);
    const to = tr.changes.mapPos(front.range.to, -1);
    return to > from ? { ...front, range: { from, to } } : null;
  },
});

/** The front matter's range in `state`, or `null`. */
export function frontOf(state: EditorState): Range | null {
  return state.field(frontField, false)?.range ?? null;
}

/**
 * Where the body starts behind the front matter `front` in `doc`: after the closing fence and the
 * line break behind it, when there is one.
 */
export function bodyStartOf(doc: Text, front: Range): number {
  const end = Math.min(front.to, doc.length);
  return doc.sliceString(end, end + 1) === '\n' ? end + 1 : end;
}
