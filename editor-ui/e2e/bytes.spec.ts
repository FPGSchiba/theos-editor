// The byte oracle on P10's corpus (spec §5.14, CE-34.1; P10's round-trip method): every corpus
// file opens in Write mode and saves identical, and every manifest edit, made through real typing
// and through the clipboard, saves exactly the oracle's bytes (`bytes/oracle.ts`). What a save
// writes is the `text` of the `record_save` call; an unchanged buffer makes no call.
//
// Each corpus file opens in the floor's tab of the recorded project: the tree row "The Choir-Hall"
// is clicked, and `record_open` answers with the corpus file instead of the recording (its LF
// text, a synthetic base, `was_crlf`, and the front range Rust would give). The first
// `record_draft` answers with the file's real draft, recorded on a project made of the corpus
// (`record_draft-corpus-<path>`, fixture `editor-corpus`), so Write mode draws what P10 measured
// with: link chips, callouts, beat rows, the front matter widget and the Markdown marks. Later
// draft calls answer `null` (skipped): the editor keeps the first draft, mapped through each
// change, which is what it shows while Rust's next answer is on its way. The CRLF file opens as its LF text, as Rust's `open`
// gives it, and its oracle is the LF text too: a CRLF record saves with LF (spec §4.2, the one
// exception to G5 Jann has made; Rust's tests prove the write itself).
//
// Not driven here: the `external` edit of B-901. Its bytes come from Rust's three-way merge
// (`draft::merge`, CE-34.2), which the page only receives; answering `record_merge` with the
// oracle would compare the oracle with itself. A paste driver for an edit that changes nothing
// (`body-start-backspace`) has nothing to cut: a cut with no selection takes the whole line
// (CodeMirror's line-wise cut), which is not that edit; the typing driver proves it.

import { expect, test, type Page } from '@playwright/test';

import { corpusFiles, openAnswer, sourceOf, type CorpusFile } from './bytes/corpus';
import { DRIVERS, editor, makeEdit, recordTab, type Driver } from './bytes/drivers';
import { oracle, toLf, type ScriptedEdit } from './bytes/oracle';
import { loadRecordings, replay, type Replay } from './support/replay';

/** Long enough for a save that would be sent to show in the calls. */
const NO_CALL_WAIT_MS = 400;

/** A link, callout or beat range of a draft. */
interface Ranged {
  range: { from: number; to: number } | null;
}

/** The parts of a recorded draft the test looks at. */
interface Draft {
  front: { from: number; to: number } | null;
  links: Ranged[];
  callouts: unknown[];
  beats: unknown[];
}

/** The recorded first draft of `file` (`crates/theos-editor/tests/recordings.rs`). */
function draftOf(file: CorpusFile): Draft {
  const name = `record_draft-corpus-${file.path.replace(/^records\//, '').replace(/\.md$/, '').replaceAll('/', '-')}`;
  const found = loadRecordings().find((r) => r.name === name);
  if (found === undefined) {
    throw new Error(`no recording ${name}: run the recordings test with UPDATE_BINDINGS=1`);
  }
  return found.value as Draft;
}

/**
 * Whether Write mode draws a widget for `draft` with the caret at the body's start: a callout, a
 * beat row, or a chip of a body link the caret does not touch.
 */
function hasWidgets(draft: Draft): boolean {
  const body = draft.front === null ? 0 : draft.front.to + 1;
  return (
    draft.callouts.length > 0 ||
    draft.beats.length > 0 ||
    draft.links.some(({ range }) => range !== null && range.from > body)
  );
}

/** The widgets Rust's draft brings: link chips, callout lines and beat rows. */
const WIDGETS = '.cm-theos-chip, .cm-theos-callout, .cm-theos-beat';

/** Opens `file` in the floor's tab, in Write mode with the focus and its first draft drawn. */
async function openInWrite(page: Page, file: CorpusFile): Promise<Replay> {
  const draft = draftOf(file);
  const mock = await replay(page, {
    os: 'linux',
    use: ['project_last', 'codex_tree-who'],
    tolerate: ['record_suggest'],
    answer: {
      record_open: openAnswer(file),
      record_draft: draft,
      // Synthetic answer: the test reads the text the save sends.
      record_save: { base: 'synthetic-saved-base', findings: [], introduced: [] },
    },
  });
  await page.goto('/');
  await page
    .locator('[data-window="codex-tree"] .tu-tree__row')
    .filter({ has: page.locator('.tu-tree__name', { hasText: 'The Choir-Hall' }) })
    .click();
  await expect(page.locator('[data-window="codex-record"] .tu-rechead__id')).toHaveText('f04-choir-hall');
  await page.keyboard.press('Control+E');
  await expect(editor(page)).toHaveClass(/cm-mode-write/);
  await expect(editor(page)).toHaveClass(/cm-focused/);
  // The draft is drawn: its field count is in the front matter widget, and its widgets show.
  await expect(editor(page).locator('.cm-theos-front-widget')).toContainText('fields');
  if (hasWidgets(draft)) {
    await expect(editor(page).locator(WIDGETS).first()).toBeVisible();
  }
  mock.answer('record_draft', null);
  return mock;
}

/** The texts of the `record_save` calls so far. */
const savedTexts = (mock: Replay): string[] =>
  mock.calls
    .filter((call) => call.cmd === 'record_save')
    .map((call) => (call.args as { text: string }).text);

/**
 * Presses Mod+S and checks what the save wrote against `expected`: one `record_save` with exactly
 * that text, or, when `expected` is the opened text, no call (an unchanged buffer saves nothing).
 */
async function saveAndExpect(page: Page, mock: Replay, opened: string, expected: string): Promise<void> {
  await page.keyboard.press('Control+S');
  if (expected === opened) {
    await page.waitForTimeout(NO_CALL_WAIT_MS);
    for (const text of savedTexts(mock)) {
      expect(text).toBe(expected);
    }
    await expect(recordTab(page)).not.toHaveAttribute('data-dirty');
    return;
  }
  await expect.poll(() => savedTexts(mock).length).toBe(1);
  expect(savedTexts(mock)[0]).toBe(expected);
}

/** Whether `driver` makes `edit` in this suite (see the header). */
function drives(file: CorpusFile, edit: ScriptedEdit, driver: Driver): boolean {
  if (edit.kind === 'external') {
    return false;
  }
  const source = sourceOf(file);
  return driver === 'typing' || oracle(source, edit) !== toLf(source);
}

for (const file of corpusFiles()) {
  // AC: CE-34.1
  test(`unedited_file_saves_identical/${file.path}`, async ({ page }) => {
    const opened = toLf(sourceOf(file));
    const mock = await openInWrite(page, file);
    await saveAndExpect(page, mock, opened, opened);
  });

  for (const edit of file.edits) {
    for (const driver of DRIVERS.filter((d) => drives(file, edit, d))) {
      // AC: CE-34.1
      test(`edit_matches_the_oracle/${file.path}/${edit.id}/${driver}`, async ({ page }) => {
        const source = sourceOf(file);
        const mock = await openInWrite(page, file);
        await makeEdit(page, driver, source, edit);
        await saveAndExpect(page, mock, toLf(source), oracle(source, edit));
      });
    }
  }
}

// AC: CE-34.1
test('typed_quotes_stay_ascii', async ({ page }) => {
  const file = corpusFiles().find((f) => f.path === 'records/world/hearth/f04-choir-hall.md');
  if (file === undefined) {
    throw new Error('the corpus has no f04-choir-hall');
  }
  const source = toLf(sourceOf(file));
  const mock = await openInWrite(page, file);
  // The caret starts at the body's start; the typed text goes in front of it.
  const typed = 'She said "hush" -- twice. ';
  await page.keyboard.type(typed);
  const at = source.indexOf('\n---\n') + '\n---\n'.length;
  await saveAndExpect(page, mock, source, source.slice(0, at) + typed + source.slice(at));
});
