// The search of the Settings screen (P14 §5.10): words match label, key and help; `@modified` keeps
// the rows changed from their default.

import { expect, test } from 'vitest';

import type { SettingsRow } from '../src/lib/ipc/bindings';
import { filterRows, isChanged, parseQuery } from '../src/settings/filter';

const theme: Extract<SettingsRow, { kind: 'setting' }> = {
  kind: 'setting',
  key: 'appearance.theme',
  label: 'Theme',
  help: 'System follows the operating system.',
  value_type: 'text',
  value: 'grid-light',
  layer: 'user',
  per_layer: [],
  layers: 'user_only',
  changed: true,
  problems: [],
  secret_set: null,
  folder: null,
};
const endpoint: SettingsRow = { ...theme, key: 'llm.endpoint', label: 'Endpoint URL', help: '', changed: false };
const rule: Extract<SettingsRow, { kind: 'rule' }> = {
  kind: 'rule',
  id: 'lore/requires',
  group: 'lore',
  class: 'configurable',
  severity: 'warning',
  layer: 'project',
  changed: true,
  choices: ['error', 'warning'],
  problems: [],
};
const fixedRule: SettingsRow = { ...rule, id: 'record/path', group: 'record', class: 'fixed', layer: 'default', changed: false };

// AC: CE-39.1
test('parseQuery separates the words from @modified', () => {
  expect(parseQuery('  Theme @MODIFIED  user ')).toEqual({ words: ['theme', 'user'], modified: true });
  expect(parseQuery('')).toEqual({ words: [], modified: false });
});

// AC: CE-39.1
test('words must all match the label, key or help', () => {
  const rows = [theme, endpoint, rule, fixedRule];
  expect(filterRows(rows, '')).toEqual(rows);
  expect(filterRows(rows, 'operating system')).toEqual([theme]);
  expect(filterRows(rows, 'llm.endpoint')).toEqual([endpoint]);
  expect(filterRows(rows, 'lore')).toEqual([rule]);
  expect(filterRows(rows, 'theme nothing')).toEqual([]);
});

// AC: CE-39.1
test('@modified keeps changed settings and rules outside their default layer', () => {
  expect(isChanged(theme)).toBe(true);
  expect(isChanged(endpoint)).toBe(false);
  expect(isChanged(rule)).toBe(true);
  expect(isChanged(fixedRule)).toBe(false);
  // A severity set equal to its default is not changed, although it is in the project layer.
  expect(isChanged({ ...rule, changed: false })).toBe(false);
  expect(filterRows([theme, endpoint, rule, fixedRule], '@modified')).toEqual([theme, rule]);
  expect(filterRows([theme, endpoint, rule, fixedRule], '@modified lore')).toEqual([rule]);
});
