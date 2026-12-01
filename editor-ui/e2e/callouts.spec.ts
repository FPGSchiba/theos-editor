// Write mode's callouts and beats (spec §5.3, §5.5): voice blocks draw in the in-world style with
// the voice head as a widget, and a developer word typed in one is marked with the rule's message;
// design callouts and `Design note:` paragraphs have their own look; a beat's attribute line is a
// `BeatRow` widget off the caret and raw on it. The records are the synthetic Codex fixture's,
// through recorded IPC: `record_draft-devword` is the floor with "Hum" replaced by "Do a playtest"
// in its voice block, and `record_draft-design-note` the floor with a `Design note:` paragraph
// added at its end.

import { expect, test, type Locator, type Page } from '@playwright/test';

import { loadRecordings, replay } from './support/replay';

/** The recording `name`. */
function recorded(name: string): { args: { text: string }; value: unknown } {
  const recording = loadRecordings().find((r) => r.name === name);
  if (recording === undefined) {
    throw new Error(`no recording ${name}`);
  }
  return recording as unknown as ReturnType<typeof recorded>;
}

/** The record window. */
const record = (page: Page): Locator => page.locator('[data-window="codex-record"]');

/** The editor in the record window. */
const editor = (page: Page): Locator => record(page).locator('.cm-editor');

/** The editor's line that contains `text`. */
const line = (page: Page, text: string | RegExp): Locator =>
  editor(page).locator('.cm-line', { hasText: text });

/** Opens the app on the recorded project and the floor, in Read mode. */
async function openFloor(page: Page): Promise<void> {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'platform', { get: () => 'Linux x86_64' });
  });
  await replay(page, {
    os: 'linux',
    use: ['project_last', 'codex_tree-who'],
    tolerate: ['record_draft', 'record_suggest'],
  });
  await page.goto('/');
  await page
    .locator('[data-window="codex-tree"] .tu-tree__row')
    .filter({ has: page.locator('.tu-tree__name', { hasText: 'The Choir-Hall' }) })
    .click();
  await expect(record(page).locator('.tu-rechead__id')).toHaveText('f04-choir-hall');
}

/** Switches to Write mode with Mod+E and waits for the focused editor. */
async function writeMode(page: Page): Promise<void> {
  await page.keyboard.press('Control+E');
  await expect(editor(page)).toHaveClass(/cm-mode-write/);
  await expect(editor(page)).toHaveClass(/cm-focused/);
}

/** The document as Source mode draws it. */
async function sourceText(page: Page): Promise<string> {
  await page.keyboard.press('Control+Shift+E');
  await expect(editor(page)).toHaveClass(/cm-mode-source/);
  return (await editor(page).locator('.cm-content > .cm-line').allTextContents()).join('\n');
}

/** Double-clicks the word `word` in `target`, which selects it. */
async function doubleClickWord(page: Page, target: Locator, word: string): Promise<void> {
  const box = await target.evaluate((element, wanted) => {
    const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
      const at = node.textContent?.indexOf(wanted) ?? -1;
      if (at >= 0) {
        const range = document.createRange();
        range.setStart(node, at);
        range.setEnd(node, at + wanted.length);
        const rect = range.getBoundingClientRect();
        return { x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 };
      }
    }
    return null;
  }, word);
  if (box === null) {
    throw new Error(`no ${word} in the line`);
  }
  await page.mouse.dblclick(box.x, box.y);
}

// AC: CE-35.3
test('voice_block_renders_in_world_and_flags_a_developer_word', async ({ page }) => {
  await openFloor(page);
  await writeMode(page);
  // Ctrl+End leaves the voice block, so its head is the widget.
  await page.keyboard.press('Control+End');
  const speech = line(page, 'climb. Hum with me');
  await expect(speech).toHaveClass(/cm-theos-voice/);
  const voiceLines = editor(page).locator('.cm-line.cm-theos-voice');
  await expect(voiceLines.filter({ hasText: 'Mother Ilse' })).toHaveCount(1);
  const head = editor(page).locator('.cm-theos-callout-head .tu-voice__head');
  await expect(head.filter({ hasText: 'In-world · Mother Ilse' })).toHaveCount(1);
  await expect(head.filter({ hasText: 'B-016 · T1 lens' })).toHaveCount(1);
  // The prose is not in-world.
  await expect(line(page, 'A half-buried resonating chamber')).not.toHaveClass(/cm-theos-voice/);

  const devword = recorded('record_draft-devword');
  const finding = (devword.value as { findings: Array<{ rule: string; message: string }> }).findings.find(
    (f) => f.rule === 'lore/inworld-vocab',
  );
  expect(finding).toBeDefined();
  // A click on the speech shows it raw; then "Hum" is replaced by the developer word.
  await speech.getByText('The Fates spin').click();
  await doubleClickWord(page, speech, 'Hum');
  await page.keyboard.type('Do a playtest');
  const mark = editor(page).locator('.cm-theos-devword');
  await expect(mark).toHaveText('playtest');
  await expect(mark).toHaveAttribute('title', finding?.message ?? '');
  await expect(line(page, 'Do a playtest with me')).toHaveClass(/cm-theos-voice/);
  expect(await sourceText(page)).toBe(devword.args.text);
});

// AC: CE-35.3
test('note_and_design_callouts_have_their_own_look', async ({ page }) => {
  await openFloor(page);
  await writeMode(page);
  await page.keyboard.press('Control+End');
  const remark = line(page, 'Synthetic design note.');
  await expect(remark).toHaveClass(/cm-theos-designnote/);
  await expect(remark).not.toHaveClass(/cm-theos-voice/);
  const design = editor(page).locator('.cm-line.cm-theos-designnote');
  await expect(design).toHaveCount(2);
  await expect(
    design.locator('.cm-theos-callout-head').filter({ hasText: 'Design note' }),
  ).toHaveCount(1);
  // Its own look: the design callout's type is not the voice block's.
  const font = (target: Locator): Promise<string> =>
    target.evaluate((element) => getComputedStyle(element).fontFamily);
  expect(await font(remark)).not.toBe(await font(line(page, 'climb. Hum with me')));

  // A `Design note:` paragraph typed at the end gets the same look.
  await page.keyboard.press('Enter');
  await page.keyboard.type('Design note: a synthetic remark.');
  const typed = line(page, 'Design note: a synthetic remark.');
  await expect(typed).toHaveClass(/cm-theos-designnote/);
  await expect(line(page, 'Synthetic words under a malformed title.')).not.toHaveClass(
    /cm-theos-designnote/,
  );
  expect(await sourceText(page)).toBe(recorded('record_draft-design-note').args.text);
});

test('beat_row_off_the_caret_raw_on_it', async ({ page }) => {
  await openFloor(page);
  await page
    .locator('[data-window="codex-used-by"] .tu-prop')
    .filter({ hasText: 'The shrine hums' })
    .click();
  await expect(record(page).locator('.tu-rechead__id')).toHaveText('S-004');
  await writeMode(page);
  const rows = editor(page).locator('.cm-theos-beat');
  const atRows = rows.filter({ has: page.locator('.tu-beat__key', { hasText: /^at$/ }) });
  await expect(atRows).toHaveCount(2);
  await expect(atRows.first()).toContainText('The Choir-Hall');
  await expect(atRows.first()).toHaveAttribute('spellcheck', 'false');
  await expect(line(page, 'at::')).toHaveCount(0);

  await atRows.first().click();
  await expect(line(page, 'at::')).toHaveCount(1);
  await expect(atRows).toHaveCount(1);
  // The other attribute lines of the beat stay rows.
  await expect(rows.filter({ has: page.locator('.tu-beat__key', { hasText: /^with$/ }) })).toHaveCount(1);
});
