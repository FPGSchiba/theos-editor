<!-- One front-matter value (P11 §5.8): text, a link chip (red when it dangles), a list of values,
     the read-only tier selector (`tu-tier`), or the rows of a map such as a lens. With `edit`
     (P12 §5.6) it is the field's editor, picked by how Rust says the field is edited. -->
<script lang="ts">
  import type { RecordTarget } from '../../lib/record-key';
  import type { FieldValue } from '../../lib/ipc/bindings';
  import FieldValueView from './FieldValue.svelte';
  import EntriesField from './fields/EntriesField.svelte';
  import EnumField from './fields/EnumField.svelte';
  import IntegerField from './fields/IntegerField.svelte';
  import LinkField from './fields/LinkField.svelte';
  import ListField from './fields/ListField.svelte';
  import TextField from './fields/TextField.svelte';
  import type { FieldEdit } from './fields/values';
  import LinkChip from './LinkChip.svelte';

  interface Props {
    /** The value; `null` only for a field being added, which has `edit`. */
    value: FieldValue | null;
    /** Opens a chip's record. */
    onopen?: ((record: RecordTarget) => void) | undefined;
    /** Makes the value editable: the field and where its ops go. */
    edit?: FieldEdit | undefined;
  }

  let { value, onopen, edit }: Props = $props();
  const editor = $derived(edit?.editor ?? { type: 'read_only' as const });

  /** The tiers the selector shows. */
  const TIERS = ['T1', 'T2', 'T3'];
</script>

{#if edit !== undefined && editor.type === 'text'}
  <TextField {edit} {value} />
{:else if edit !== undefined && editor.type === 'integer'}
  <IntegerField {edit} {value} min={editor.min} max={editor.max} />
{:else if edit !== undefined && editor.type === 'enum'}
  <EnumField {edit} {value} values={editor.values} />
{:else if edit !== undefined && (editor.type === 'link' || editor.type === 'links')}
  <LinkField {edit} {value} kinds={editor.kinds} many={editor.type === 'links'} {onopen} />
{:else if edit !== undefined && editor.type === 'text_list'}
  <ListField {edit} {value} />
{:else if edit !== undefined && editor.type === 'entries'}
  <EntriesField {edit} {value} />
{:else if value === null}
  <span></span>
{:else if value.type === 'text'}
  <span>{value.value}</span>
{:else if value.type === 'link'}
  <LinkChip id={value.value.id} shown={value.value.shown} target={value.value.target} {onopen} />
{:else if value.type === 'list'}
  {#each value.value as item, index (index)}
    <FieldValueView value={item} {onopen} />
  {/each}
{:else if value.type === 'tier'}
  <span class="tu-tier tu-tier--sm" role="img" aria-label="tier {value.value}">
    {#each TIERS as tier (tier)}
      <span class="tu-tier__opt" class:is-active={tier === value.value}
        ><span class="tu-tier__n">{tier}</span></span
      >
    {/each}
  </span>
{:else if value.type === 'map'}
  <span class="map">
    {#each value.value as row (row.key)}
      <span class="entry"><span class="tu-dim">{row.key}</span> <FieldValueView value={row.value} {onopen} /></span>
    {/each}
  </span>
{/if}

<style>
  .map {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
</style>
