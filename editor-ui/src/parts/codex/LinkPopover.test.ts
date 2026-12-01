// The popover's words (spec §5.4): an empty answer names the kinds the place allows.

import { render } from 'svelte/server';
import { expect, test } from 'vitest';

import LinkPopover from './LinkPopover.svelte';

/** The popover drawn for an answer with no hits. */
function empty(kinds: string[], query: string): string {
  return render(LinkPopover, {
    props: { slot: 'the `at::` link', kinds, hits: [], selected: 0, at: { left: 0, top: 0 }, query, onpick: () => undefined },
  }).body;
}

test('an_empty_answer_names_the_kinds_and_the_query', () => {
  const html = empty(['location', 'floor'], 'xyz');
  expect(html).toContain('No location or floor matches `xyz`.');
  expect(html).toContain('0 matches');
});

test('an_empty_answer_for_every_kind', () => {
  expect(empty([], 'xyz')).toContain('No record matches `xyz`.');
});
