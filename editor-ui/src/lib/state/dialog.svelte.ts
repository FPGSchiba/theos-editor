// The app's own dialog (P12 §5.7): a question with a few answers, drawn by `shell/Dialog.svelte`
// instead of the browser's `confirm`. `ask` shows it and resolves with the answer chosen; Esc or a
// click outside it chooses the last answer, which is the one that changes nothing (Cancel). The
// element that had the focus before it opened gets the focus back when it closes.

import { tick } from 'svelte';

/** The question the dialog shows. */
export interface Question {
  /** The title, which names the dialog. */
  title: string;
  /** The text under it. */
  text: string;
  /** The answers, as button labels; the last one is Esc's. */
  choices: readonly string[];
}

/** The open question, or `null`. */
export const dialog = $state<{ question: Question | null }>({ question: null });

/** Resolves the open question's promise. */
let resolveOpen: ((choice: string) => void) | null = null;

/** The element that had the focus when the dialog opened. */
let returnTo: HTMLElement | null = null;

/**
 * Shows the dialog with `title`, `text` and the answers `choices`, and resolves with the answer
 * chosen. A question asked while another is open answers that one with its last choice first.
 */
export function ask(title: string, text: string, choices: readonly string[]): Promise<string> {
  const open = dialog.question;
  if (open !== null) {
    void answer(open.choices.at(-1) ?? '');
  } else {
    returnTo = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  }
  dialog.question = { title, text, choices };
  return new Promise((resolve) => {
    resolveOpen = resolve;
  });
}

/** Answers the open question with `choice`, closes the dialog and gives the focus back. */
export async function answer(choice: string): Promise<void> {
  const resolve = resolveOpen;
  if (dialog.question === null || resolve === null) {
    return;
  }
  resolveOpen = null;
  dialog.question = null;
  resolve(choice);
  await tick();
  if (dialog.question === null) {
    returnTo?.focus();
    returnTo = null;
  }
}

/** Answers the open question with its last choice (Esc, a click outside). */
export function dismiss(): void {
  const open = dialog.question;
  if (open !== null) {
    void answer(open.choices.at(-1) ?? '');
  }
}
