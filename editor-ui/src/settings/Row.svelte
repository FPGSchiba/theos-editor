<!-- One row of a settings page (screen 10, `.set`): the name, what it is for and its key, the
     control, and where the value comes from. What is wrong with the row, and why a write was
     refused, show under it. Narrow pages stack the three columns. -->
<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    /** The label, or a rule's id. */
    name: string;
    /** What the row is for. */
    help?: string;
    /** The key or id shown in small type after the help. */
    code?: string;
    /** Whether the value differs from its default: a mark on the row's left edge. */
    changed?: boolean;
    /** What is wrong with the row, from the backend. */
    problems?: readonly string[];
    /** Why the last write of the row was refused. */
    refused?: string | undefined;
    /** The identity the page tests find the row by. */
    id: string;
    /** The control column. */
    control?: Snippet;
    /** The scope column: the layer of the value. */
    scope?: Snippet;
  }

  let { name, help = '', code, changed = false, problems = [], refused, id, control, scope }: Props =
    $props();
</script>

<div class="set" class:is-mod={changed} data-row={id}>
  <span class="name inst-body">{name}</span>
  <span class="desc inst-body tu-dim"
    >{help}{#if code !== undefined}{help === '' ? '' : ' '}<span class="key data-xs tu-mute">{code}</span
      >{/if}</span
  >
  <span class="ctl">{@render control?.()}</span>
  <span class="scope data-xs tu-dim">{@render scope?.()}</span>
  {#each problems as problem (problem)}
    <span class="note inst-body warn">{problem}</span>
  {/each}
  {#if refused !== undefined}
    <span class="note inst-body refused" role="alert">{refused}</span>
  {/if}
</div>

<style>
  .set {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 230px 92px;
    gap: var(--sp-4) var(--sp-16);
    align-items: center;
    padding: var(--sp-10) var(--sp-16);
    border-top: 1px dashed var(--border);
    border-left: 2px solid transparent;
  }

  .set.is-mod {
    border-left-color: var(--borderHi);
  }

  .name {
    font-weight: 600;
    color: var(--text);
    overflow-wrap: anywhere;
  }

  .desc {
    grid-column: 1;
    overflow-wrap: anywhere;
  }

  .ctl {
    grid-column: 2;
    grid-row: 1 / span 2;
    display: flex;
    align-items: center;
    gap: var(--sp-6);
    flex-wrap: wrap;
    min-width: 0;
  }

  .scope {
    grid-column: 3;
    grid-row: 1 / span 2;
    justify-self: end;
    text-align: right;
  }

  .note {
    grid-column: 1 / -1;
  }

  .warn {
    color: var(--sig-warn);
  }

  .refused {
    color: var(--sig-reject);
  }

  /* The page's own width decides, not the window's: the page sits in a column of any width. */
  @container (max-width: 560px) {
    .set {
      grid-template-columns: minmax(0, 1fr);
    }

    .ctl,
    .scope {
      grid-column: 1;
      grid-row: auto;
      justify-self: start;
      text-align: left;
    }
  }
</style>
