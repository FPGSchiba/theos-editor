// Mounts the `[[` popover on the body (Svelte 5 `mount`) with props that change in place, so a
// press of an arrow key moves the highlight without mounting the popover again.

import { mount, unmount } from 'svelte';

import type { RecordRef } from '../../lib/ipc/bindings';
import LinkPopover from './LinkPopover.svelte';

/** What `LinkPopover` shows. */
export interface PopoverProps {
  /** The slot the link fills, such as "the `at::` link". */
  slot: string;
  /** The kinds the slot allows; empty for every kind. */
  kinds: string[];
  /** The records that fit, best first. */
  hits: RecordRef[];
  /** The index of the highlighted hit. */
  selected: number;
  /** The viewport position of the popover's top left corner. */
  at: { left: number; top: number };
  /** The typed query, marked in the titles. */
  query?: string;
  /** Called with the id of the hit a press on a row chose. */
  onpick: (id: string) => void;
}

/** A popover on screen. */
export interface PopoverHandle {
  /** Shows `next` in place of what the popover shows. */
  set: (next: PopoverProps) => void;
  /** Takes the popover down. */
  unmount: () => void;
}

/** Mounts the popover on the body with `props`. */
export function showPopover(props: PopoverProps): PopoverHandle {
  const state = $state(props);
  const instance = mount(LinkPopover, { target: document.body, props: state });
  return {
    set: (next) => void Object.assign(state, next),
    unmount: () => void unmount(instance),
  };
}
