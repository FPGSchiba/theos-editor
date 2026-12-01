// The searches a link field makes (spec §5.6): one per allowed kind, with the typed id prefix.

import { expect, test } from 'vitest';

import type { RecordRef } from '../../../lib/ipc/bindings';
import { fieldQueries, mergeHits } from './hits';

/** A synthetic record. */
function ref(id: string): RecordRef {
  return { id, kind: 'location', path: `${id}.md`, title: null, status: null, never: false, locked: [] };
}

test('one_search_per_kind_with_the_id_prefix', () => {
  expect(fieldQueries('fa', ['location', 'floor'])).toEqual(['#fa :location', '#fa :floor']);
  expect(fieldQueries('', ['band'])).toEqual([':band']);
  expect(fieldQueries(' f 0 ', [])).toEqual(['#f0']);
  expect(fieldQueries('', [])).toEqual([]);
});

test('merged_hits_keep_the_kinds_order_and_each_record_once', () => {
  const merged = mergeHits([[ref('a'), ref('b')], [ref('b'), ref('c')]], 20);
  expect(merged.map((hit) => hit.id)).toEqual(['a', 'b', 'c']);
  expect(mergeHits([[ref('a'), ref('b'), ref('c')]], 2).map((hit) => hit.id)).toEqual(['a', 'b']);
});
