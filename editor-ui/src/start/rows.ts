// The rows of Start's list (P14 §5.8): what to write about a row, and which rows a search and a
// kind filter keep. Plain functions, so a unit test reads them.

import type { ProjectRow } from '../lib/ipc/bindings';

/** The kinds the filter offers, as the segmented control names them. */
export const KIND_FILTERS = ['All', 'Content', 'Game', 'Tools'] as const;

/** One of the filter's options. */
export type KindFilter = (typeof KIND_FILTERS)[number];

/** The `kind` each filter keeps; a project with no kind is a content project. */
const KIND_OF: Record<Exclude<KindFilter, 'All'>, string> = {
  Content: 'content',
  Game: 'game',
  Tools: 'tool',
};

/** The kind of `row` as a project is read: `content` when it names none. */
export function kindOf(row: ProjectRow): string {
  return row.kind ?? 'content';
}

/** The rows of `rows` whose name or path holds `query` (any case) and that `filter` keeps. */
export function visibleRows(
  rows: readonly ProjectRow[],
  query: string,
  filter: KindFilter,
): ProjectRow[] {
  const needle = query.trim().toLowerCase();
  return rows.filter(
    (row) =>
      (filter === 'All' || kindOf(row) === KIND_OF[filter]) &&
      (needle === '' ||
        row.name.toLowerCase().includes(needle) ||
        row.path.toLowerCase().includes(needle)),
  );
}

/** The last open as words: `3 min ago`, `yesterday`, a date after a month; `never opened` for 0. */
export function ago(openedAt: number, nowMs: number): string {
  if (openedAt === 0) {
    return 'never opened';
  }
  const seconds = Math.max(0, Math.floor(nowMs / 1000) - openedAt);
  const minutes = Math.floor(seconds / 60);
  const hours = Math.floor(minutes / 60);
  const days = Math.floor(hours / 24);
  if (minutes < 1) {
    return 'just now';
  }
  if (hours < 1) {
    return `${minutes} min ago`;
  }
  if (days < 1) {
    return `${hours} h ago`;
  }
  if (days < 2) {
    return 'yesterday';
  }
  return days < 30 ? `${days} days ago` : new Date(openedAt * 1000).toISOString().slice(0, 10);
}

/** The name of the folder a path ends in, for either kind of separator; `''` for an empty path. */
export function folderName(path: string): string {
  return path.split(/[\\/]/).findLast((part) => part !== '') ?? '';
}
