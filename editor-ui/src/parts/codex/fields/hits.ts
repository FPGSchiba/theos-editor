// The records a link field may name (spec §5.6): P11's search (`codex_search`) with `#<query>` for
// the id prefix and `:<kind>` for the kind. Its filters all have to hold, so "any of these kinds"
// is one search per kind (a field allows one to three), merged in the kinds' order.

import { commands, type RecordRef } from '../../../lib/ipc/bindings';
import { call } from '../../../lib/ipc/client';

/** The most records a link field lists. */
export const FIELD_HIT_LIMIT = 20;

/** The searches for `query` in `kinds`: one per kind, or one over every kind when none is named. */
export function fieldQueries(query: string, kinds: readonly string[]): string[] {
  const prefix = query.replace(/\s+/g, '');
  const id = prefix === '' ? [] : [`#${prefix}`];
  if (kinds.length === 0) {
    return id;
  }
  return kinds.map((kind) => [...id, `:${kind}`].join(' '));
}

/** The hits of several searches in order, each record once, at most `limit`. */
export function mergeHits(lists: readonly (readonly RecordRef[])[], limit: number): RecordRef[] {
  const seen = new Set<string>();
  const merged: RecordRef[] = [];
  for (const hit of lists.flat()) {
    if (!seen.has(hit.id) && merged.length < limit) {
      seen.add(hit.id);
      merged.push(hit);
    }
  }
  return merged;
}

/** The records of `kinds` whose id starts with `query`. */
export async function fieldHits(query: string, kinds: readonly string[]): Promise<RecordRef[]> {
  const answers = await Promise.all(
    fieldQueries(query, kinds).map((text) => call(commands.codexSearch(text, FIELD_HIT_LIMIT))),
  );
  return mergeHits(
    answers.map((answer) => answer.hits),
    FIELD_HIT_LIMIT,
  );
}
