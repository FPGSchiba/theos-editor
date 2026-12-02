<!-- A link or links field (spec §5.6): chips, ✕ on each chip of a list, and an input whose
     popover (the `[[` popover's look, with the field as its slot) lists the records of the kinds
     the field allows. Front-matter links are plain ids; a pick writes the id. -->
<script lang="ts">
  import { onDestroy } from 'svelte';

  import type { FieldValue, RecordRef } from '../../../lib/ipc/bindings';
  import type { RecordTarget } from '../../../lib/record-key';
  import LinkChip from '../LinkChip.svelte';
  import { showPopover, type PopoverHandle, type PopoverProps } from '../popover.svelte';
  import { fieldHits } from './hits';
  import { linksOf, setList, setText, type FieldEdit } from './values';

  interface Props {
    /** The field. */
    edit: FieldEdit;
    /** Its value; `null` for a field being added. */
    value: FieldValue | null;
    /** The kinds the field allows. */
    kinds: string[];
    /** Whether the field holds a list of links. */
    many: boolean;
    /** Opens a chip's record. */
    onopen?: ((record: RecordTarget) => void) | undefined;
  }

  let { edit, value, kinds, many, onopen }: Props = $props();

  /** How long typing pauses before the records are asked for, as in the `[[` popover. */
  const DELAY_MS = 80;

  const links = $derived(linksOf(value));
  let query = $state('');
  let hits: RecordRef[] = [];
  let selected = 0;
  let asked = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let popover: PopoverHandle | null = null;
  let input: HTMLInputElement | undefined = $state();

  /** What the popover shows now. */
  function popoverProps(): PopoverProps {
    const rect = input?.getBoundingClientRect();
    return {
      slot: `the \`${edit.key}\` field`,
      kinds,
      hits,
      selected,
      query,
      at: { left: rect?.left ?? 0, top: (rect?.bottom ?? 0) + 2 },
      onpick: pick,
    };
  }

  function render(): void {
    if (popover === null) {
      popover = showPopover(popoverProps());
    } else {
      popover.set(popoverProps());
    }
  }

  function close(): void {
    clearTimeout(timer);
    asked += 1;
    popover?.unmount();
    popover = null;
  }

  async function ask(): Promise<void> {
    const seq = ++asked;
    const text = query;
    let found: RecordRef[] = [];
    try {
      found = await fieldHits(text, kinds);
    } catch {
      // A failed search shows no records; the next key asks again.
    }
    if (seq !== asked || document.activeElement !== input) {
      return;
    }
    hits = found;
    selected = 0;
    render();
  }

  function schedule(): void {
    clearTimeout(timer);
    timer = setTimeout(() => void ask(), DELAY_MS);
  }

  function pick(id: string): void {
    const ids = links.map((link) => link.id);
    if (!many) {
      if (ids[0] !== id) {
        edit.onpatch([setText(edit.key, id)]);
      }
    } else if (!ids.includes(id)) {
      edit.onpatch([setList(edit.key, [...ids, id])]);
    }
    query = '';
    close();
  }

  function keydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      event.preventDefault();
      query = '';
      close();
      return;
    }
    if (popover === null || hits.length === 0) {
      return;
    }
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      selected = (selected + (event.key === 'ArrowDown' ? 1 : hits.length - 1)) % hits.length;
      render();
    } else if (event.key === 'Enter' || event.key === 'Tab') {
      const hit = hits[selected];
      if (hit !== undefined) {
        event.preventDefault();
        pick(hit.id);
      }
    }
  }

  const remove = (index: number): void =>
    edit.onpatch([setList(edit.key, links.filter((_, at) => at !== index).map((link) => link.id))]);

  onDestroy(close);
</script>

<span class="links">
  {#each links as link, index (index)}
    <span class="chip">
      <LinkChip id={link.id} shown={link.shown} target={link.target} {onopen} />
      {#if many}
        <button class="x" type="button" aria-label="Remove {link.id} from {edit.key}" onclick={() => remove(index)}
          >✕</button
        >
      {/if}
    </span>
  {/each}
  <span class="tu-input add">
    <input
      bind:this={input}
      type="text"
      aria-label="Link for {edit.key}"
      aria-haspopup="listbox"
      placeholder={many || links.length === 0 ? '+ link' : 'replace'}
      spellcheck="false"
      bind:value={query}
      oninput={schedule}
      onfocus={schedule}
      onblur={close}
      onkeydown={keydown}
    />
  </span>
</span>

<style>
  .links {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-4);
    align-items: center;
    min-width: 0;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-2);
  }

  .x {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--textDim);
    cursor: pointer;
  }

  .add {
    height: auto;
    min-width: 0;
    flex: 1;
  }
</style>
