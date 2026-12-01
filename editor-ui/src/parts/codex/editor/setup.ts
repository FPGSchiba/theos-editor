// The extensions of a record's editor (spec §5.1, §5.2), put together in one place: the guard,
// the mode compartment, the app's keys over CodeMirror's text-editing defaults, the history,
// spell check, the theme, and the Markdown language of `@codemirror/lang-markdown` (for display
// marks only: Rust owns the meaning of the text). The history and the app's keys sit in compartments, so a
// save can start a fresh history, and the editor's component puts the app's keys in when it mounts
// the view (`Editor.svelte`, `run.ts`): the command table imports the sessions, so the sessions
// cannot import it back.

import { defaultKeymap, history, historyKeymap } from '@codemirror/commands';
import { markdownLanguage } from '@codemirror/lang-markdown';
import { LanguageSupport } from '@codemirror/language';
import {
  Compartment,
  EditorState,
  Text,
  type Extension,
  type TransactionSpec,
} from '@codemirror/state';
import { EditorView, keymap } from '@codemirror/view';

import type { Range } from '../../../lib/ipc/bindings';
import { draftField } from './context';
import { devWordMarks } from './devwords';
import { continueMarkup } from './enter';
import { findingMarks } from './findings';
import { bodyStartOf, frontField, frontOf } from './front';
import { frontGuard } from './guard';
import { modeExtension, type Mode } from './modes';
import { spellcheck } from './spell';
import { linkSuggest } from './suggest';
import { theme } from './theme';

/** The editor's history; a save reconfigures it with a fresh `history()` (spec §5.7). */
export const historySlot = new Compartment();

/**
 * Empties the history of an editor (after a save or a command undo, spec §5.7). A compartment
 * that gets the same history again keeps the history's state, so the history leaves the editor
 * in one transaction and a fresh one comes back in the next.
 */
export function resetHistory(view: { dispatch(spec: TransactionSpec): void }): void {
  view.dispatch({ effects: historySlot.reconfigure([]) });
  view.dispatch({ effects: historySlot.reconfigure(history()) });
}

/** The app's keys (`appKeys`), set by the editor's component for the OS of the moment. */
export const keysSlot = new Compartment();

/** What a record's editor starts with. */
export interface EditorSeed {
  /** The record's file, project-relative; read each time it is needed, since the file may move. */
  readonly path: string;
  /** The file as LF text. */
  text: string;
  /** Its front matter, from P02; `null` for a text without one. */
  front: Range | null;
  /** The mode to start in. */
  mode: Mode;
  /** The view whose state the guard reads (the view is made from this state). */
  view: () => EditorView | null;
  /** Called after every change of the document. */
  changed: (state: EditorState) => void;
}

/** The extensions of a record's editor. */
function extensions(seed: EditorSeed): Extension {
  return [
    frontField.init(() => (seed.front === null ? null : { range: seed.front, fields: null })),
    frontGuard(() => {
      const view = seed.view();
      return view === null ? null : frontOf(view.state);
    }),
    modeExtension(seed.mode),
    keysSlot.of([]),
    // Enter continues callout and list markup, else adds a line break and nothing else: no
    // copied indentation (P10's base).
    keymap.of([{ key: 'Enter', run: continueMarkup }, ...defaultKeymap, ...historyKeymap]),
    historySlot.of(history()),
    // The Markdown language alone: `markdown()` would pull in HTML, CSS and JavaScript parsers for
    // embedded code, which the editor does not highlight.
    new LanguageSupport(markdownLanguage),
    spellcheck,
    draftField,
    findingMarks,
    devWordMarks,
    linkSuggest(seed),
    theme,
    EditorView.updateListener.of((update) => {
      if (update.docChanged) {
        seed.changed(update.state);
      }
    }),
  ];
}

/** The start state of a record's editor, with the caret at the body's start. */
export function editorState(seed: EditorSeed): EditorState {
  const doc = Text.of(seed.text.split('\n'));
  const anchor = seed.front === null ? 0 : bodyStartOf(doc, seed.front);
  return EditorState.create({ doc, selection: { anchor }, extensions: extensions(seed) });
}
