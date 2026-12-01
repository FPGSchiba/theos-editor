// The pages of the open records (P11 §5.8): what `record_view` answered for each open tab, keyed
// by the tab's file (two files may carry one id), and why the last record could not be opened.
// Nothing here is stored on a record; a page is the index's view at the time it was loaded.

import type { RecordPage } from '../../lib/ipc/bindings';

/**
 * The last failure to open, reload or edit a record: `key` is the file it belongs to, or `null`
 * when it belongs to no open file (a record that could not be opened).
 */
export interface PageError {
  key: string | null;
  /** What failed: opening the record, opening it for editing, or reloading its page. */
  cause?: 'open' | 'edit' | 'reload';
  text: string;
}

/** The loaded pages by the key of their file (`recordKey`), and the last failure to open one. */
export interface Pages {
  byKey: Record<string, RecordPage>;
  error: PageError | null;
}

/** The pages of the open records. */
export const pages = $state<Pages>({ byKey: {}, error: null });

/** Keeps `page` as the page of the file `key`; clears the failure of that file or of no file. */
export function storePage(key: string, page: RecordPage): void {
  pages.byKey[key] = page;
  const owner = pages.error?.key;
  if (owner === key || owner === null) {
    pages.error = null;
  }
}

/** Drops the page of the file `key`, whose tab closed, and that file's failure. */
export function forgetPage(key: string): void {
  delete pages.byKey[key];
  if (pages.error?.key === key) {
    pages.error = null;
  }
}

/** Clears the failure of the file `key` that `cause` set, e.g. once its record opened for editing. */
export function clearError(key: string, cause: 'edit'): void {
  if (pages.error?.key === key && pages.error.cause === cause) {
    pages.error = null;
  }
}

/**
 * The failure to show while the file `active` is the active tab: one of no file, or the active
 * file's own; another tab's failure waits until that tab is shown.
 */
export function shownError(active: string | null): PageError | null {
  const error = pages.error;
  return error !== null && (error.key === null || error.key === active) ? error : null;
}

/** The page of the file `key`, or `null` when none is loaded. */
export function pageOf(key: string | null): RecordPage | null {
  return key === null ? null : (pages.byKey[key] ?? null);
}
