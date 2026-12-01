// The rows of Start's list (P14 §5.8): the search and the kind filter, the words for the last
// open, and the folder name of a path.

import { expect, test } from 'vitest';

import type { ProjectRow } from '../src/lib/ipc/bindings';
import { ago, folderName, kindOf, visibleRows, type KindFilter } from '../src/start/rows';

const row = (name: string, kind: string | null, path = `D:\\dev\\${name}`): ProjectRow => ({
  path,
  name,
  kind,
  records: 1,
  opened_at: 0,
  state: 'openable',
});

const ROWS = [
  row('tower', 'content'),
  row('plain', null),
  row('hollow', 'game'),
  row('magic', 'tool', 'E:\\tools\\spell'),
];

// AC: CE-38.1
test('the filter keeps a kind, and a project with no kind is a content project', () => {
  const names = (filter: KindFilter): string[] => visibleRows(ROWS, '', filter).map((r) => r.name);
  expect(names('All')).toEqual(['tower', 'plain', 'hollow', 'magic']);
  expect(names('Content')).toEqual(['tower', 'plain']);
  expect(names('Game')).toEqual(['hollow']);
  expect(names('Tools')).toEqual(['magic']);
  expect(kindOf(row('plain', null))).toBe('content');
});

// AC: CE-38.1
test('the search matches the name and the path, in any case', () => {
  const names = (query: string): string[] => visibleRows(ROWS, query, 'All').map((r) => r.name);
  expect(names('TOW')).toEqual(['tower']);
  expect(names('spell')).toEqual(['magic']);
  expect(names('  dev\\ho ')).toEqual(['hollow']);
  expect(names('nothing')).toEqual([]);
});

test('ago writes minutes, hours, days and then the date', () => {
  const now = 1_700_000_000_000;
  const before = (seconds: number): number => now / 1000 - seconds;
  expect(ago(0, now)).toBe('never opened');
  expect(ago(before(20), now)).toBe('just now');
  expect(ago(before(10 * 60), now)).toBe('10 min ago');
  expect(ago(before(3 * 3600), now)).toBe('3 h ago');
  expect(ago(before(30 * 3600), now)).toBe('yesterday');
  expect(ago(before(3 * 86400), now)).toBe('3 days ago');
  expect(ago(1_690_000_000, now)).toBe('2023-07-22');
  expect(ago(before(-50), now)).toBe('just now');
});

test('folderName is the last part of a path with either separator', () => {
  expect(folderName('D:\\dev\\tower\\')).toBe('tower');
  expect(folderName('/home/jann/tower')).toBe('tower');
  expect(folderName('')).toBe('');
});
