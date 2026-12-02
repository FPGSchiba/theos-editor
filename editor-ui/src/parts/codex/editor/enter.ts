// Enter in a callout and a list (spec §5.3): `@codemirror/lang-markdown`'s
// `insertNewlineContinueMarkup` continues the markup (`> `, `- `, `1. ` with the next number). On
// an empty continued list item it ends the list (`nonTightLists: false`: the library would
// otherwise move the item down and keep the list). On an empty `> ` line the library adds one more
// quoted line, so a callout could never be left by Enter; there the line's marker goes and a
// blank line follows, which ends the block quote (a line typed right under a quote would join it
// as a lazy line). Elsewhere Enter adds a line break and nothing else.

import { insertNewline } from '@codemirror/commands';
import { insertNewlineContinueMarkupCommand } from '@codemirror/lang-markdown';
import { syntaxTree } from '@codemirror/language';
import { EditorSelection, type EditorState, type StateCommand } from '@codemirror/state';

/** The library's command, ending a list on an empty item. */
const continueLists = insertNewlineContinueMarkupCommand({ nonTightLists: false });

/** A line with nothing but block-quote markers and spaces. */
const EMPTY_QUOTED = /^[\s>]*>[\s>]*$/;

/** Whether `pos` lies in a block quote of `state`'s Markdown tree. */
function inQuote(state: EditorState, pos: number): boolean {
  let node = syntaxTree(state).resolveInner(pos, -1);
  for (;;) {
    if (node.name === 'Blockquote') {
      return true;
    }
    const parent = node.parent;
    if (parent === null) {
      return false;
    }
    node = parent;
  }
}

/** Ends the block quote of an empty quoted line under a single caret at its end. */
const endQuote: StateCommand = (target) => {
  const { state } = target;
  const range = state.selection.main;
  if (state.selection.ranges.length > 1 || !range.empty) {
    return false;
  }
  const line = state.doc.lineAt(range.head);
  if (range.head !== line.to || !EMPTY_QUOTED.test(line.text) || !inQuote(state, range.head)) {
    return false;
  }
  target.dispatch(
    state.update({
      changes: { from: line.from, to: line.to, insert: state.lineBreak },
      selection: EditorSelection.cursor(line.from + state.lineBreak.length),
      scrollIntoView: true,
      userEvent: 'input',
    }),
  );
  return true;
};

/** Enter: ends an empty callout line, continues callout and list markup, else a line break. */
export const continueMarkup: StateCommand = (target) =>
  endQuote(target) || continueLists(target) || insertNewline(target);
