// Inline marks for the draft's findings (spec §5.5): a wavy underline under every finding that
// has a range, red for an error and the warn colour for a warning. The ranges come from Rust.
// The rule `lore/inworld-vocab` is left out: its words are marked as developer words (Task 12).

import type { Extension } from '@codemirror/state';
import { Decoration, EditorView } from '@codemirror/view';

import { draftField } from './context';

/** The rule whose findings the developer-word marks draw instead. */
const DEV_WORD_RULE = 'lore/inworld-vocab';

const error = Decoration.mark({ class: 'cm-theos-error' });
const warn = Decoration.mark({ class: 'cm-theos-warn' });

/** The finding marks over the draft's ranges. */
export const findingMarks: Extension = [
  EditorView.decorations.compute([draftField], (state) => {
    const draft = state.field(draftField);
    if (draft === null) {
      return Decoration.none;
    }
    const length = state.doc.length;
    const marks = draft.findings.flatMap((finding) => {
      const range = finding.range;
      if (
        range === null ||
        finding.rule === DEV_WORD_RULE ||
        range.to <= range.from ||
        range.to > length
      ) {
        return [];
      }
      return [(finding.severity === 'error' ? error : warn).range(range.from, range.to)];
    });
    return Decoration.set(marks, true);
  }),
  EditorView.baseTheme({
    '.cm-theos-error': {
      textDecoration: 'underline wavy var(--sig-reject)',
      textUnderlineOffset: '2px',
    },
    '.cm-theos-warn': {
      textDecoration: 'underline wavy var(--sig-warn)',
      textUnderlineOffset: '2px',
    },
  }),
];
