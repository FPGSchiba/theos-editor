// The merge offers of the record tabs (spec §5.9): a dirty tab whose file changed on disk keeps
// the disk's version ("theirs") here until Merge, Compare or Keep mine settles it, and the texts of
// its compare view while that is open. Save asks here whether an offer is up, and repeats it then.

import type { OpenedView } from '../../../lib/ipc/bindings';

/** The texts the compare view shows: mine (or the merged seed) on the left, the disk on the right. */
export interface CompareTexts {
  /** The buffer as it was when the compare view opened. */
  mine: string;
  /** The disk's text. */
  theirs: string;
  /** The left side's text when it is not `mine`: a merge with conflicts. */
  seed?: string;
}

/** The merge offer of one tab. */
export interface Offer {
  /** The file as it is on disk now. */
  theirs: OpenedView;
  /** The compare view's texts while it is open, else `null`. */
  compare: CompareTexts | null;
  /**
   * The disk's version the open compare view shows, else `null`. Done settles with this one, not
   * with a newer `theirs` that arrived while the view was open and that the user has not seen.
   */
  compared: OpenedView | null;
}

/** The offers by tab key. */
const offers = $state<Record<string, Offer>>({});

/** The offer of the tab `key`, if one is up. */
export function offerOf(key: string): Offer | undefined {
  return offers[key];
}

/** Shows the offer for the tab `key` with the disk's version `theirs`, or updates the one up. */
export function putOffer(key: string, theirs: OpenedView): void {
  const known = offers[key];
  if (known === undefined) {
    offers[key] = { theirs, compare: null, compared: null };
  } else {
    known.theirs = theirs;
  }
}

/**
 * Opens the compare view of the offer of the tab `key` with `texts`, whose right side is the disk's
 * version `compared`, or closes it (`null`).
 */
export function setCompare(
  key: string,
  open: { texts: CompareTexts; compared: OpenedView } | null,
): void {
  const known = offers[key];
  if (known !== undefined) {
    known.compare = open?.texts ?? null;
    known.compared = open?.compared ?? null;
  }
}

/** Removes the offer of the tab `key`. */
export function dropOffer(key: string): void {
  delete offers[key];
}

/** Moves the offer of the tab `from` to the tab's new key `to` (its file moved). */
export function moveOffer(from: string, to: string): void {
  const known = offers[from];
  if (known !== undefined) {
    delete offers[from];
    offers[to] = known;
  }
}

/** The bar's words for the record `id` whose file changed on disk while it was edited. */
export function offerText(id: string): string {
  return `${id} changed on disk while you edited it.`;
}
