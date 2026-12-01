// What the search of the Settings screen keeps (P14 §5.10): a row stays when it matches every
// word of the query in its label, key and help (or a rule's id, group and class, or a
// generator's id, adapter and produces), and `@modified` keeps only the rows changed from their
// default. Pure functions, so a unit test reads them without a page.

import type { SettingsRow } from '../lib/ipc/bindings';

/** The token that keeps changed rows only. */
export const MODIFIED = '@modified';

/** The words of `query` that are not `@modified`, lower case, and whether it names `@modified`. */
export function parseQuery(query: string): { words: string[]; modified: boolean } {
  const tokens = query.toLowerCase().split(/\s+/).filter((token) => token !== '');
  return {
    words: tokens.filter((token) => token !== MODIFIED),
    modified: tokens.includes(MODIFIED),
  };
}

/** Whether the row differs from its default: a changed setting or rule, a generator outside the default layer. */
export function isChanged(row: SettingsRow): boolean {
  switch (row.kind) {
    case 'setting':
      return row.changed;
    case 'rule':
      return row.changed;
    case 'generator':
      return row.layer !== 'default';
    case 'about':
      return false;
  }
}

/** The text a search looks in, lower case. */
function haystack(row: SettingsRow): string {
  switch (row.kind) {
    case 'setting':
      return `${row.label} ${row.key} ${row.help}`;
    case 'rule':
      return `${row.id} ${row.group} ${row.class}`;
    case 'generator':
      return `${row.id} ${row.adapter} ${row.produces.join(' ')}`;
    case 'about':
      return `${row.label} ${row.value}`;
  }
}

/** The rows of `rows` the `query` keeps, in order. */
export function filterRows(rows: readonly SettingsRow[], query: string): SettingsRow[] {
  const { words, modified } = parseQuery(query);
  return rows.filter((row) => {
    if (modified && !isChanged(row)) {
      return false;
    }
    const text = haystack(row).toLowerCase();
    return words.every((word) => text.includes(word));
  });
}
