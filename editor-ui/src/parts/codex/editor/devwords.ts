// Developer words (spec §5.5, CE-35.3): each `lore/inworld-vocab` finding of the last draft marks
// its range with `cm-theos-devword`, a wavy underline in the `sig-reject` token, and the finding's
// message as the mark's title, shown on hover. Which words are developer words is Rust's answer
// (P04's rule); the finding marks (`findings.ts`) leave this rule to this module.

import type { Extension } from '@codemirror/state';
import { Decoration, EditorView } from '@codemirror/view';

import { draftField } from './context';

/** The rule whose findings are developer words. */
export const DEV_WORD_RULE = 'lore/inworld-vocab';

/** The developer-word marks over the draft's ranges, and their look. */
export const devWordMarks: Extension = [
  EditorView.decorations.compute([draftField], (state) => {
    const draft = state.field(draftField);
    if (draft === null) {
      return Decoration.none;
    }
    const length = state.doc.length;
    const marks = draft.findings.flatMap(({ rule, range, message }) =>
      rule !== DEV_WORD_RULE || range === null || range.to <= range.from || range.to > length
        ? []
        : [
            Decoration.mark({ class: 'cm-theos-devword', attributes: { title: message } }).range(
              range.from,
              range.to,
            ),
          ],
    );
    return Decoration.set(marks, true);
  }),
  EditorView.baseTheme({
    '.cm-theos-devword': {
      textDecoration: 'underline wavy var(--sig-reject)',
      textUnderlineOffset: '2px',
    },
  }),
];
