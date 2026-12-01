<!-- The `[[` link popover (`tu-pop`, Theos UI's LinkAutocomplete): the slot the link fills, the
     records that fit it with the typed query marked, and the keys that act on it. The editor's
     suggest extension mounts it on the body and moves `selected` with the arrow keys; a press on a
     row picks it without taking the focus from the editor. -->
<script lang="ts">
  import KindGlyph from '../../components/KindGlyph.svelte';
  import type { PopoverProps } from './popover.svelte';

  let { slot, kinds, hits, selected, at, query = '', onpick }: PopoverProps = $props();

  /** The parts of `title` around the first occurrence of the query, case-insensitive. */
  function marked(title: string): { before: string; hit: string; after: string } {
    const index = query === '' ? -1 : title.toLowerCase().indexOf(query.toLowerCase());
    if (index < 0) {
      return { before: title, hit: '', after: '' };
    }
    return {
      before: title.slice(0, index),
      hit: title.slice(index, index + query.length),
      after: title.slice(index + query.length),
    };
  }

  /** Keeps the focus in the editor while a row is pressed. */
  function keepFocus(event: MouseEvent): void {
    event.preventDefault();
  }
</script>

<div
  class="tu-pop pop"
  role="listbox"
  aria-label="Link to record"
  tabindex="-1"
  style:left="{at.left}px"
  style:top="{at.top}px"
  onmousedown={keepFocus}
>
  <div class="tu-pop__head">
    <span class="slot">{slot}</span>
    <span class="tu-spacer"></span>
    <span class="kinds"
      >{hits.length} {hits.length === 1 ? 'match' : 'matches'} · {kinds.length === 0
        ? 'all kinds'
        : kinds.join(', ')}</span
    >
  </div>
  {#if hits.length === 0}
    <div class="tu-pop__row empty">
      No {kinds.length === 0 ? 'record' : kinds.join(' or ')} matches `{query}`.
    </div>
  {/if}
  {#each hits as hit, index (hit.id)}
    {@const parts = marked(hit.title ?? hit.id)}
    <div
      class="tu-pop__row"
      class:is-active={index === selected}
      role="option"
      tabindex="-1"
      aria-selected={index === selected}
      data-kind={hit.kind}
      onclick={() => onpick(hit.id)}
      onkeydown={() => undefined}
    >
      {#if hit.kind !== null}<KindGlyph kind={hit.kind} />{:else}<span></span>{/if}
      <span class="tu-pop__id">{hit.id}</span>
      <span class="tu-pop__title"
        >{parts.before}{#if parts.hit !== ''}<mark>{parts.hit}</mark>{/if}{parts.after}</span
      >
      <span class="tu-pop__kind">{hit.kind ?? ''}</span>
    </div>
  {/each}
  <div class="tu-pop__foot"><span>↑↓ move</span><span>⏎ insert</span><span>esc close</span></div>
</div>

<style>
  .pop {
    position: fixed;
    z-index: 50;
  }
  .empty {
    display: block;
    color: var(--textDim);
  }
  .tu-pop__foot > span,
  .tu-pop__kind {
    color: var(--textDim);
  }
</style>
