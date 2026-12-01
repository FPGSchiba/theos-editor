<!-- A map field such as a lens (spec §5.6): one row per entry, its text edited inline (`SetEntry`)
     and removed with ✕ (`RemoveEntry`), and a row that adds an entry. -->
<script lang="ts">
  import type { FieldValue, PatchOpView } from '../../../lib/ipc/bindings';
  import FieldValueView from '../FieldValue.svelte';
  import InlineInput from './InlineInput.svelte';
  import type { FieldEdit } from './values';

  interface Props {
    /** The field. */
    edit: FieldEdit;
    /** Its value; `null` for a field being added. */
    value: FieldValue | null;
  }

  let { edit, value }: Props = $props();
  const rows = $derived(value?.type === 'map' ? value.value : []);
  let entry = $state('');

  const setEntry = (name: string, text: string): PatchOpView => ({
    op: 'set_entry',
    key: edit.key,
    entry: name,
    value: { type: 'text', value: text },
  });

  function add(text: string): void {
    const name = entry.trim();
    if (name !== '' && text !== '') {
      edit.onpatch([setEntry(name, text)]);
      entry = '';
    }
  }
</script>

<span class="entries">
  {#each rows as row (row.key)}
    <span class="entry">
      <span class="name">{row.key}</span>
      {#if row.value.type === 'text'}
        <InlineInput
          label="{edit.key} {row.key}"
          value={row.value.value}
          oncommit={(text) => edit.onpatch([setEntry(row.key, text)])}
        />
      {:else}
        <FieldValueView value={row.value} />
      {/if}
      <button
        class="x"
        type="button"
        aria-label="Remove {row.key} from {edit.key}"
        onclick={() => edit.onpatch([{ op: 'remove_entry', key: edit.key, entry: row.key }])}>✕</button
      >
    </span>
  {/each}
  <span class="entry">
    <span class="tu-input name-input">
      <input type="text" aria-label="New entry of {edit.key}" placeholder="+ entry" spellcheck="false" bind:value={entry} />
    </span>
    <InlineInput label="Value of the new entry of {edit.key}" value="" oncommit={add} />
  </span>
</span>

<style>
  .entries {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-width: 0;
    flex: 1;
  }

  .entry {
    display: flex;
    gap: var(--sp-4);
    align-items: center;
    min-width: 0;
  }

  .name {
    color: var(--textDim);
  }

  .name-input {
    height: auto;
    width: 30%;
  }

  .x {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--textDim);
    cursor: pointer;
  }
</style>
