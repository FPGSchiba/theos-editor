// Enter in Write and Source mode (spec §5.3): in a callout and a list it continues the markup
// (`> `, `- `, `1. `), and on an empty continued line it ends the block.

import { markdownLanguage } from '@codemirror/lang-markdown';
import { ensureSyntaxTree, LanguageSupport } from '@codemirror/language';
import { EditorState, type Transaction } from '@codemirror/state';
import { expect, test } from 'vitest';

import { continueMarkup } from './enter';

/** `text` after Enter with the caret at its end: the new text, with `|` at the caret. */
function enter(text: string): string {
  let state = EditorState.create({
    doc: text,
    selection: { anchor: text.length },
    extensions: [new LanguageSupport(markdownLanguage)],
  });
  ensureSyntaxTree(state, state.doc.length, 5000);
  const ran = continueMarkup({
    state,
    dispatch: (tr: Transaction) => {
      state = tr.state;
    },
  });
  expect(ran).toBe(true);
  const at = state.selection.main.head;
  const doc = state.doc.toString();
  return `${doc.slice(0, at)}|${doc.slice(at)}`;
}

// Synthetic text, not canon.
test('enter_at_the_end_of_a_quoted_line_continues_the_callout', () => {
  expect(enter('> [!voice] [[mother-ilse]]\n> Synthetic words.')).toBe(
    '> [!voice] [[mother-ilse]]\n> Synthetic words.\n> |',
  );
});

test('enter_on_an_empty_quoted_line_ends_the_callout', () => {
  expect(enter('> [!voice] [[mother-ilse]]\n> Synthetic words.\n> ')).toBe(
    '> [!voice] [[mother-ilse]]\n> Synthetic words.\n\n|',
  );
});

test('enter_continues_and_ends_a_bullet_list', () => {
  expect(enter('- Synthetic item')).toBe('- Synthetic item\n- |');
  expect(enter('- Synthetic item\n- ')).toBe('- Synthetic item\n|');
});

test('enter_continues_and_ends_a_numbered_list', () => {
  expect(enter('1. Synthetic item')).toBe('1. Synthetic item\n2. |');
  expect(enter('1. Synthetic item\n2. ')).toBe('1. Synthetic item\n|');
});

test('enter_in_prose_adds_a_line_break_only', () => {
  expect(enter('Synthetic prose')).toBe('Synthetic prose\n|');
});
