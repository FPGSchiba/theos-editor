<!-- The side window's body (P11 §5.8, screen 01): the open record's front matter in file order,
     with "+ field" and its schema, or, on the second tab, every link into it.
     Once the record's editing session has a draft (P12 §5.6; it opens when the tab becomes active,
     in every mode), the rows come from the draft and are editable: an
     edit patches the buffer through Rust, "+ field" adds a field the kind has, ✕ removes one.
     Until then (or when the file cannot be opened) the rows are read-only. -->
<script lang="ts">
  import KindGlyph from '../../components/KindGlyph.svelte';
  import Note from '../../components/Note.svelte';
  import PropRow from '../../components/PropRow.svelte';
  import type { FieldSlot, PatchOpView } from '../../lib/ipc/bindings';
  import type { RecordTarget } from '../../lib/record-key';
  import { draftOf } from './editor/draft.svelte';
  import { sessionOf } from './editor/session.svelte';
  import FieldValue from './FieldValue.svelte';
  import AddField from './fields/AddField.svelte';
  import { patchBuffer } from './fields/apply';
  import type { FieldEdit } from './fields/values';
  import { pageOf } from './pages.svelte';
  import { activeKey, openRecord, sideSelection } from './tabs.svelte';

  /** The hint on the read-only `id` (spec §3: renaming is P06's `Rename`). */
  const RENAME_HINT = 'Renaming arrives with the rename command';

  const key = $derived(activeKey());
  const page = $derived(pageOf(key));
  const session = $derived(key === null ? undefined : sessionOf(key));
  const draft = $derived(key === null || session?.view == null ? null : draftOf(key));
  const open = (record: RecordTarget): void => void openRecord(record);

  /** The message of the last refused patch of each field, by tab key and field key. */
  let errors = $state<Record<string, string>>({});
  /** The field being added, on the tab it was picked on. */
  let pending = $state<{ tab: string; slot: FieldSlot } | null>(null);

  const errorKey = (field: string): string => `${key ?? ''}
${field}`;
  const adding = $derived(
    pending !== null && pending.tab === key && draft?.fields.every((f) => f.key !== pending?.slot.key) === true
      ? pending.slot
      : null,
  );

  /** Patches the buffer with `ops` for the field `field`, keeping a refusal's message for its row. */
  async function patch(field: string, ops: PatchOpView[]): Promise<void> {
    if (session === undefined) {
      return;
    }
    const at = errorKey(field);
    const message = await patchBuffer(session, ops);
    if (message === null) {
      delete errors[at];
      if (pending?.slot.key === field) {
        pending = null;
      }
    } else {
      errors[at] = message;
    }
  }

  const editOf = (field: string, editor: FieldEdit['editor'], required: boolean): FieldEdit => ({
    key: field,
    editor,
    required,
    onpatch: (ops) => void patch(field, ops),
  });
</script>

{#snippet error(field: string)}
  {#if errors[errorKey(field)] !== undefined}
    <span class="error" role="alert">{errors[errorKey(field)]}</span>
  {/if}
{/snippet}

<div class="tu-window__body">
  {#if page === null}
    <Note>The open record's fields, and the records that link to it.</Note>
  {:else if sideSelection.index === 0 && draft !== null}
    <div class="tu-fm tu-instrument" data-editable>
      {#each draft.fields as field, index (`${index}:${field.key}`)}
        <div class="tu-fm__row" class:is-invalid={errors[errorKey(field.key)] !== undefined} data-key={field.key}>
          <span class="tu-fm__key">{field.key}</span>
          <span class="tu-fm__val">
            {#if field.key === 'kind' && field.value.type === 'text'}
              <span class="tu-kindtag" data-kind={field.value.value}
                ><KindGlyph kind={field.value.value} />{field.value.value}</span
              >
            {:else}
              <FieldValue value={field.value} onopen={open} edit={editOf(field.key, field.editor, field.required)} />
            {/if}
            {#if field.key === 'id'}
              <span class="hint">{RENAME_HINT}</span>
            {/if}
            {#if !field.required && field.editor.type !== 'read_only'}
              <button
                class="remove"
                type="button"
                aria-label="Remove {field.key}"
                title="Remove {field.key}"
                onclick={() => void patch(field.key, [{ op: 'remove', key: field.key }])}>✕</button
              >
            {/if}
          </span>
          {@render error(field.key)}
        </div>
      {/each}
      {#if adding !== null}
        <div class="tu-fm__row" class:is-invalid={errors[errorKey(adding.key)] !== undefined} data-key={adding.key}>
          <span class="tu-fm__key">{adding.key}</span>
          <span class="tu-fm__val">
            <FieldValue value={null} edit={editOf(adding.key, adding.editor, false)} />
            <button class="remove" type="button" aria-label="Cancel {adding.key}" onclick={() => (pending = null)}
              >✕</button
            >
          </span>
          {@render error(adding.key)}
        </div>
      {/if}
    </div>
    <div class="foot">
      <AddField
        missing={draft.missing.filter((slot) => slot.key !== adding?.key)}
        onadd={(slot) => key !== null && (pending = { tab: key, slot })}
      />
      <span class="tu-spacer"></span>
      <span class="tu-mono tu-dim data-sm">schema · {page.header.record.kind ?? 'record'} v1</span>
    </div>
  {:else if sideSelection.index === 0}
    <div class="tu-fm tu-instrument">
      {#each page.front_matter as field, index (index)}
        <div class="tu-fm__row">
          <span class="tu-fm__key">{field.key}</span>
          <span class="tu-fm__val">
            {#if field.key === 'kind' && field.value.type === 'text'}
              <span class="tu-kindtag" data-kind={field.value.value}
                ><KindGlyph kind={field.value.value} />{field.value.value}</span
              >
            {:else}
              <FieldValue value={field.value} onopen={open} />
            {/if}
          </span>
        </div>
      {/each}
    </div>
    <div class="foot">
      <button
        class="tu-btn tu-btn--dashed tu-btn--sm"
        type="button"
        disabled>+ field</button
      >
      <span class="tu-spacer"></span>
      <span class="tu-mono tu-dim data-sm">schema · {page.header.record.kind ?? 'record'} v1</span>
    </div>
  {:else}
    <div class="links-in">
      {#each page.links_in as link, index (index)}
        <PropRow
          kind={link.source.kind}
          value={`${link.source.id} ${link.source.title ?? ''}`}
          type={link.slot}
          onclick={() => open(link.source)}
        />
      {:else}
        <Note>No record links here.</Note>
      {/each}
    </div>
  {/if}
</div>

<style>
  .tu-fm {
    border: 0;
  }

  .hint {
    color: var(--textDim);
  }

  .remove {
    margin-left: auto;
    padding: 0 var(--sp-2);
    border: 0;
    background: transparent;
    color: var(--textDim);
    cursor: pointer;
  }

  .error {
    grid-column: 1 / -1;
    color: var(--sig-reject);
  }

  .foot {
    display: flex;
    gap: var(--sp-6);
    align-items: center;
    padding: var(--sp-6) var(--sp-10);
    border-top: 1px solid var(--border);
  }
</style>
