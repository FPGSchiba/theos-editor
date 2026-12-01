<!-- An enum field (spec §5.6): the values as buttons, the current one pressed. A tier is the
     `tu-tier` selector, any other enum (such as `status`) status chips: the current one in its
     status colour, the others neutral. -->
<script lang="ts">
  import type { FieldValue } from '../../../lib/ipc/bindings';
  import { setText, textOf, type FieldEdit } from './values';

  interface Props {
    /** The field. */
    edit: FieldEdit;
    /** Its value; `null` for a field being added. */
    value: FieldValue | null;
    /** The values the kind allows. */
    values: string[];
  }

  let { edit, value, values }: Props = $props();
  const current = $derived(textOf(value));
  const pick = (choice: string): void => {
    if (choice !== current) {
      edit.onpatch([setText(edit.key, choice)]);
    }
  };
</script>

{#if value?.type === 'tier'}
  <span class="tu-tier tu-tier--sm" role="group" aria-label={edit.key}>
    {#each values as choice (choice)}
      <button
        class="tu-tier__opt"
        class:is-active={choice === current}
        type="button"
        aria-pressed={choice === current}
        onclick={() => pick(choice)}><span class="tu-tier__n">{choice}</span></button
      >
    {/each}
  </span>
{:else}
  <span class="choices" role="group" aria-label={edit.key}>
    {#each values as choice (choice)}
      <button
        class="tu-status choice"
        data-status={choice === current ? choice : undefined}
        type="button"
        aria-pressed={choice === current}
        onclick={() => pick(choice)}>{choice}</button
      >
    {/each}
  </span>
{/if}

<style>
  .choices {
    display: inline-flex;
    gap: var(--sp-4);
  }

  .choice {
    border: 0;
    cursor: pointer;
  }

  /* An inactive choice is neutral: an outline in the border colour, its name in textDim. */
  .choice[aria-pressed='false'] {
    background: transparent;
    color: var(--textDim);
    box-shadow: inset 0 0 0 1px var(--border);
  }

  .choice[aria-pressed='true'] {
    box-shadow: inset 0 0 0 1px var(--sig-attention);
  }
</style>
