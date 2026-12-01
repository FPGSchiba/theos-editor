// Write mode's front matter (spec §5.2): its lines are one block widget ("front matter · 7 fields
// · edit in the panel"), which is also an atomic range, and no selection may rest in it. The
// line break behind the closing fence stays visible, so the first body line keeps a line of its
// own. A front matter that ends the file has no line behind it, so it is hidden inline (WebKit
// puts the caret nowhere after a block that ends the document: P10's finding).

import { EditorSelection, EditorState, type Extension } from '@codemirror/state';
import { Decoration, EditorView, WidgetType, type DecorationSet } from '@codemirror/view';

import { bodyStartOf, frontField } from './front';

/** The one line that stands for the front matter. */
class FrontWidget extends WidgetType {
  constructor(readonly fields: number | null) {
    super();
  }

  override eq(other: FrontWidget): boolean {
    return other.fields === this.fields;
  }

  override toDOM(): HTMLElement {
    const line = document.createElement('div');
    line.className = 'cm-theos-front-widget ms-meta';
    line.setAttribute('spellcheck', 'false');
    const count =
      this.fields === null ? '' : ` · ${this.fields} ${this.fields === 1 ? 'field' : 'fields'}`;
    line.textContent = `front matter${count} · edit in the panel`;
    return line;
  }

  override ignoreEvent(): boolean {
    return false;
  }
}

/** The front matter's start, its body start and its field count in `state`, or `null`. */
function hidden(state: EditorState): { from: number; body: number; fields: number | null } | null {
  const front = state.field(frontField, false) ?? null;
  if (front === null) {
    return null;
  }
  const body = bodyStartOf(state.doc, front.range);
  return body > front.range.from ? { from: front.range.from, body, fields: front.fields } : null;
}

/** The widget over the front matter's lines. */
function widgetOf(state: EditorState): DecorationSet {
  const front = hidden(state);
  if (front === null) {
    return Decoration.none;
  }
  const widget = new FrontWidget(front.fields);
  if (state.doc.sliceString(front.body - 1, front.body) !== '\n') {
    return Decoration.set(Decoration.replace({ widget }).range(front.from, front.body));
  }
  const last = state.doc.lineAt(front.body - 1).to;
  return Decoration.set(Decoration.replace({ widget, block: true }).range(front.from, last));
}

/** The front matter and the line break behind it, which the caret steps over as one. */
function atomic(view: EditorView): DecorationSet {
  const front = hidden(view.state);
  return front === null
    ? Decoration.none
    : Decoration.set(Decoration.replace({}).range(front.from, front.body));
}

/** `selection` with every end inside `from`..`body` moved to `body`, or `null` when none is. */
function clamped(selection: EditorSelection, from: number, body: number): EditorSelection | null {
  const inside = (pos: number): boolean => pos >= from && pos < body;
  if (!selection.ranges.some((range) => inside(range.anchor) || inside(range.head))) {
    return null;
  }
  const clamp = (pos: number): number => (inside(pos) ? body : pos);
  return EditorSelection.create(
    selection.ranges.map((range) => EditorSelection.range(clamp(range.anchor), clamp(range.head))),
    selection.mainIndex,
  );
}

/** Moves every selection that reaches into the front matter to the body. */
const keepSelectionInBody = EditorState.transactionFilter.of((tr) => {
  const front = hidden(tr.startState);
  if (front === null) {
    return tr;
  }
  const from = tr.changes.mapPos(front.from, -1);
  const body = tr.changes.mapPos(front.body, 1);
  const selection = clamped(tr.newSelection, from, body);
  return selection === null ? tr : [tr, { selection, sequential: true }];
});

/** Write mode's front matter: the widget, its atomic range and the selection kept in the body. */
export const frontWidget: Extension = [
  EditorView.decorations.compute([frontField, 'doc'], widgetOf),
  EditorView.atomicRanges.of(atomic),
  keepSelectionInBody,
];

/** The selection of `state` moved out of the front matter, for a switch into Write mode. */
export function selectionInBody(state: EditorState): EditorSelection | undefined {
  const front = hidden(state);
  return front === null ? undefined : (clamped(state.selection, front.from, front.body) ?? undefined);
}
