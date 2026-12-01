// How a manifest edit gets into the editor (ported from P10's `drivers.ts`), with real input only:
// no test-only hook in the app. The caret goes where the edit starts with the arrow keys in Source
// mode, whose lines are the document's lines (Write mode hides marks and the front matter, so a
// step there is not one character of the text); a range is selected there with Shift+ArrowRight,
// and the edit is made in Write mode:
// - `typing`: `keyboard.type` for text (a line break is Enter), Delete and Backspace for
//   deletions, Mod+A for select-all;
// - `paste`: the clipboard events CodeMirror handles, dispatched on its content with a
//   `DataTransfer`: `paste` for text, `cut` of the selected range for deletions.
// CodeMirror draws only the lines near the viewport; the caret's moves scroll each line into view.

import { expect, type Locator, type Page } from '@playwright/test';

import {
  changesOf,
  oracle,
  resolveAnchor,
  toLf,
  type ScriptedEdit,
  type SimpleEdit,
  type TextChange,
} from './oracle';

/** The two ways an edit is made. */
export type Driver = 'typing' | 'paste';
export const DRIVERS: readonly Driver[] = ['typing', 'paste'];

/** The most Mod+Z presses `undo-all` makes before it gives up. */
const MAX_UNDO = 50;

/** The editor in the record window. */
export const editor = (page: Page): Locator =>
  page.locator('[data-window="codex-record"] .cm-editor');

/** The record's tab: every corpus file opens in the floor's tab (`bytes.spec.ts`). */
export const recordTab = (page: Page): Locator =>
  page.locator('[data-window="codex-record"]').getByRole('tab', { name: /f04-choir-hall/ });

async function toMode(page: Page, mode: 'write' | 'source'): Promise<void> {
  await page.keyboard.press(mode === 'write' ? 'Control+E' : 'Control+Shift+E');
  await expect(editor(page)).toHaveClass(new RegExp(`cm-mode-${mode}`));
  await expect(editor(page)).toHaveClass(/cm-focused/);
}

/** The number of characters (graphemes, as the arrow keys step) in `text`. */
function characters(text: string): number {
  return [...new Intl.Segmenter('en', { granularity: 'grapheme' }).segment(text)].length;
}

async function pressTimes(page: Page, key: string, times: number): Promise<void> {
  for (let n = 0; n < times; n += 1) {
    await page.keyboard.press(key);
  }
}

/**
 * Selects `from`..`to` of `text`, the document as it is now, with the keys in Source mode, whose
 * characters are the document's: Mod+Home, ArrowRight to `from` and Shift+ArrowRight to `to`, one
 * character (grapheme) per press; then Write mode, which keeps the selection. ArrowDown would step
 * by drawn lines, and long lines wrap. Each move scrolls the caret into view, so the line it is on
 * is drawn.
 */
async function select(page: Page, text: string, from: number, to: number): Promise<void> {
  await toMode(page, 'source');
  await page.keyboard.press('Control+Home');
  await pressTimes(page, 'ArrowRight', characters(text.slice(0, from)));
  await pressTimes(page, 'Shift+ArrowRight', characters(text.slice(from, to)));
  await toMode(page, 'write');
}

/** Sends `event` with a clipboard holding `plain` (and `html`) to the editor's content. */
async function clipboard(page: Page, event: 'paste' | 'cut', plain = '', html?: string): Promise<void> {
  await editor(page)
    .locator('.cm-content')
    .evaluate(
      (content, { type, plainText, htmlText }) => {
        const data = new DataTransfer();
        if (type === 'paste') {
          data.setData('text/plain', plainText);
          if (htmlText !== undefined) {
            data.setData('text/html', htmlText);
          }
        }
        content.dispatchEvent(
          new ClipboardEvent(type, { clipboardData: data, bubbles: true, cancelable: true }),
        );
      },
      { type: event, plainText: plain, htmlText: html },
    );
}

/** `change` with the text it keeps at both ends left out: what a person would retype. */
function smallest(text: string, change: TextChange): TextChange {
  const old = text.slice(change.from, change.to);
  let head = 0;
  while (head < old.length && head < change.insert.length && old[head] === change.insert[head]) {
    head += 1;
  }
  let tail = 0;
  while (
    tail < old.length - head &&
    tail < change.insert.length - head &&
    old[old.length - 1 - tail] === change.insert[change.insert.length - 1 - tail]
  ) {
    tail += 1;
  }
  return {
    from: change.from + head,
    to: change.to - tail,
    insert: change.insert.slice(head, change.insert.length - tail),
  };
}

/** Puts `insert` in place of the selection (or deletes it), by `driver`. */
async function replaceSelection(page: Page, driver: Driver, insert: string, html?: string): Promise<void> {
  if (driver === 'paste') {
    await clipboard(page, insert === '' && html === undefined ? 'cut' : 'paste', insert, html);
  } else if (insert === '') {
    await page.keyboard.press('Delete');
  } else {
    await page.keyboard.type(insert);
  }
}

/** One text change made at its place, the text before it being `text`. */
async function change(page: Page, driver: Driver, text: string, whole: TextChange): Promise<void> {
  const { from, to, insert } = smallest(text, whole);
  await select(page, text, from, to);
  await replaceSelection(page, driver, insert);
}

/** A plain insert or delete, `text` being the document before it. */
async function simple(page: Page, driver: Driver, text: string, edit: SimpleEdit): Promise<void> {
  if (edit.kind === 'insert' || driver === 'paste') {
    // The clipboard deletes what is selected: the oracle's range.
    for (const one of changesOf(text, edit)) {
      await change(page, driver, text, one);
    }
    return;
  }
  // Typing deletes with the keys, from the anchor, as often as the edit says.
  const at = resolveAnchor(text, edit.at);
  await select(page, text, at, at);
  for (let n = 0; n < edit.length; n += 1) {
    await page.keyboard.press(edit.backward === true ? 'Backspace' : 'Delete');
  }
}

/** Mod+Z until the tab is clean, so the command undo (`record_undo`) is never reached. */
async function undoAll(page: Page): Promise<void> {
  for (let n = 0; n < MAX_UNDO; n += 1) {
    if ((await recordTab(page).getAttribute('data-dirty')) !== 'true') {
      return;
    }
    await page.keyboard.press('Control+Z');
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => done(null))));
  }
  throw new Error(`the tab is still dirty after ${MAX_UNDO} undos`);
}

/**
 * Makes `edit` on the open record, whose text is `original` (as on disk), by `driver`. The editor
 * is in Write mode with the focus when it starts and ends.
 */
export async function makeEdit(page: Page, driver: Driver, original: string, edit: ScriptedEdit): Promise<void> {
  const text = toLf(original);
  switch (edit.kind) {
    case 'insert':
    case 'delete':
      await simple(page, driver, text, edit);
      return;
    case 'select-all-type':
      await page.keyboard.press('Control+A');
      await replaceSelection(page, driver, edit.text);
      return;
    case 'paste': {
      const at = resolveAnchor(text, edit.at);
      await select(page, text, at, at);
      if (driver === 'paste') {
        await clipboard(page, 'paste', edit.plain, edit.html);
      } else {
        await page.keyboard.type(toLf(edit.plain));
      }
      return;
    }
    case 'undo-all': {
      // Each step on the text the one before left, then everything taken back.
      let model = text;
      for (const step of edit.edits) {
        await simple(page, driver, model, step);
        model = oracle(model, step);
      }
      await undoAll(page);
      return;
    }
    case 'external':
      throw new Error('external: made by the merge flow, not by a driver (see bytes.spec.ts)');
    default:
      // beat-param, note-state, link-insert, link-delete: the oracle's change, retyped or pasted.
      for (const one of changesOf(text, edit)) {
        await change(page, driver, text, one);
      }
  }
}
