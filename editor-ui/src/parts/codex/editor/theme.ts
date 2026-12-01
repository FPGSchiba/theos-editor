// The editor's look (spec §5.2), from the design tokens only: colours and spacing are `var(--…)`
// tokens, and the text takes the manuscript register through the `ms-body` class on the content.

import type { Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';

/** The editor's theme. */
export const theme: Extension = [
  EditorView.lineWrapping,
  EditorView.contentAttributes.of({ class: 'ms-body' }),
  EditorView.theme({
    '&': { color: 'var(--textProse)', background: 'transparent' },
    '&.cm-focused': { outline: 'none' },
    '.cm-scroller': { fontFamily: 'var(--font-ui)' },
    '.cm-content': { caretColor: 'var(--text)', padding: '0' },
    '.cm-line': { padding: '0' },
    '.cm-cursor, .cm-dropCursor': { borderLeftColor: 'var(--text)' },
    '&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection': {
      background: 'var(--borderHi)',
    },
    '.cm-theos-front': { color: 'var(--textDim)' },
    '.cm-theos-front-widget': {
      color: 'var(--textDim)',
      borderBottom: '1px solid var(--border)',
      padding: 'var(--sp-4) 0',
      marginBottom: 'var(--sp-8)',
    },
  }),
];
