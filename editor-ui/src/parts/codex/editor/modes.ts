// Write and Source mode (spec §5.2, decision 0001): two sets of extensions in one compartment of
// the same view, so text, history and selection carry over. Write's set is the live preview: the
// front-matter widget, link chips, Markdown marks, callouts and beat rows. Read mode is P11's
// Svelte view; the editor keeps Write's set meanwhile, unseen.

import { Compartment, type Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';

import { openRecord } from '../tabs.svelte';
import { beats } from './beats';
import { callouts } from './callouts';
import { frontWidget, selectionInBody } from './frontwidget';
import { linkChips } from './links';
import { markdownMarks } from './marks';
import { frontLines } from './spell';
import { closeSuggest } from './suggest';

/** A record tab's mode. */
export type Mode = 'read' | 'write' | 'source';

/** The compartment that holds the mode's extensions. */
const slot = new Compartment();

const write: Extension = [
  frontWidget,
  linkChips((target) => void openRecord(target)),
  markdownMarks(),
  callouts(),
  beats((target) => void openRecord(target)),
  EditorView.editorAttributes.of({ class: 'cm-mode-write' }),
];
const source: Extension = [frontLines, EditorView.editorAttributes.of({ class: 'cm-mode-source' })];

/** The extensions of `mode`; Read keeps Write's. */
function forMode(mode: Mode): Extension {
  return mode === 'source' ? source : write;
}

/** The mode compartment, set to `mode`. */
export function modeExtension(mode: Mode): Extension {
  return slot.of(forMode(mode));
}

/** Switches `view` to `mode`; for Write and Read, a selection in the front matter moves to the body. */
export function switchMode(view: EditorView, mode: Mode): void {
  view.dispatch({
    effects: [slot.reconfigure(forMode(mode)), closeSuggest.of(null)],
    selection: mode === 'source' ? undefined : selectionInBody(view.state),
  });
}
