// The maximize button's id is one source: Rust's `snap::BUTTON_ID` names it for the snap-layout
// plugin, `MAXIMIZE_BUTTON_ID` for the page, and the component uses the constant.

import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { expect, test } from 'vitest';

import { MAXIMIZE_BUTTON_ID } from '../src/lib/ipc/window';

const read = (relative: string): string =>
  readFileSync(fileURLToPath(new URL(relative, import.meta.url)), 'utf8');

// AC: CE-84.1
test('the maximize button id is the id the snap-layout plugin is given', () => {
  const rust = read('../../crates/theos-editor/src/snap.rs');
  const literal = /pub const BUTTON_ID: &str = "([^"]+)";/.exec(rust);
  expect(literal, 'snap.rs declares BUTTON_ID').not.toBeNull();
  expect(MAXIMIZE_BUTTON_ID).toBe(literal?.[1]);
});

// AC: CE-84.1
test('WindowControls puts that constant on the maximize button', () => {
  const component = read('../src/shell/WindowControls.svelte');
  expect(component).toContain('id={MAXIMIZE_BUTTON_ID}');
});
