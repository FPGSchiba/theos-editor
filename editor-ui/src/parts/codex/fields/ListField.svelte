<!-- A list of texts (spec §5.6): the items, each with ✕, and an input that adds one on Enter. -->
<script lang="ts">
  import type { FieldValue } from '../../../lib/ipc/bindings';
  import { itemsOf, setList, type FieldEdit } from './values';

  interface Props {
    /** The field. */
    edit: FieldEdit;
    /** Its value; `null` for a field being added. */
    value: FieldValue | null;
  }

  let { edit, value }: Props = $props();
  const items = $derived(itemsOf(value));
  let next = $state('');

  function add(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      next = '';
      return;
    }
    const item = next.trim();
    if (event.key !== 'Enter' || item === '') {
      return;
    }
    event.preventDefault();
    edit.onpatch([setList(edit.key, [...items, item])]);
    next = '';
  }

  const remove = (index: number): void =>
    edit.onpatch([setList(edit.key, items.filter((_, at) => at !== index))]);
</script>

<span class="items">
  {#each items as item, index (index)}
    <span class="tu-chip tu-chip--ghost item"
      >{item}<button
        class="x"
        type="button"
        aria-label="Remove {item} from {edit.key}"
        onclick={() => remove(index)}>✕</button
      ></span
    >
  {/each}
  <span class="tu-input add">
    <input
      type="text"
      aria-label="New item of {edit.key}"
      placeholder="+ item"
      spellcheck="false"
      bind:value={next}
      onkeydown={add}
    />
  </span>
</span>

<style>
  .items {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-4);
    align-items: center;
    min-width: 0;
  }

  .item {
    --c: var(--textDim);
    text-transform: none;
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
