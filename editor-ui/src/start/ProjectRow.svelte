<!-- One project of Start's list (P14 §5.8, screen 09): its kind glyph, name, kind tag, path and what
     is known of it, and the buttons that fit its state. A missing folder offers Remove instead of
     Open; a game or tool project says it needs the engine extension and has no Open. -->
<script lang="ts">
  import type { ProjectRow } from '../lib/ipc/bindings';
  import { ago, kindOf } from './rows';

  interface Props {
    /** The project. */
    row: ProjectRow;
    /** Whether the project is pinned. */
    pinned: boolean;
    /** The time now, in milliseconds. */
    now: number;
    /** Opens the project. */
    onopen: (path: string) => void;
    /** Pins (`true`) or unpins (`false`) the project. */
    ontoggle: (path: string, pin: boolean) => void;
    /** Takes the project off the lists. */
    onremove: (path: string) => void;
  }

  let { row, pinned, now, onopen, ontoggle, onremove }: Props = $props();

  const kind = $derived(kindOf(row));
  const glyph = $derived(
    row.state === 'missing' ? '✕' : kind === 'game' ? '▲' : kind === 'tool' ? '◎' : '◈',
  );
  const detail = $derived(
    row.state === 'missing'
      ? 'drive not connected?'
      : row.state === 'needs_engine'
        ? 'needs the engine extension to open'
        : `${row.records} records · opened ${ago(row.opened_at, now)}`,
  );
</script>

<div class="row" class:pinned data-project-row data-path={row.path} data-state={row.state}>
  <span class="glyph tu-mono" class:missing={row.state === 'missing'} aria-hidden="true"
    >{glyph}</span
  >
  <span class="tu-row">
    <span class="name inst-heading" class:dim={row.state !== 'openable'}>{row.name}</span>
    {#if row.state === 'missing'}
      <span class="missing-tag data-sm">FOLDER MISSING</span>
    {:else}
      <span class="tu-tiertag">{kind.toUpperCase()}</span>
    {/if}
  </span>
  <span class="actions">
    {#if row.state === 'openable'}
      <button
        class="tu-btn tu-btn--secondary tu-btn--sm"
        type="button"
        aria-label="Open {row.name}"
        onclick={() => onopen(row.path)}>Open</button
      >
    {:else if row.state === 'needs_engine'}
      <button
        class="tu-btn tu-btn--secondary tu-btn--sm"
        type="button"
        disabled
        title="The engine extension arrives later">Get engine extension · later</button
      >
    {:else}
      <button
        class="tu-btn tu-btn--ghost tu-btn--sm"
        type="button"
        aria-label="Remove {row.name}"
        onclick={() => onremove(row.path)}>Remove</button
      >
    {/if}
    {#if row.state !== 'missing'}
      <button
        class="tu-btn tu-btn--ghost tu-btn--sm"
        type="button"
        aria-label="{pinned ? 'Unpin' : 'Pin'} {row.name}"
        onclick={() => ontoggle(row.path, !pinned)}>{pinned ? 'Unpin' : 'Pin'}</button
      >
    {/if}
  </span>
  <span class="path data-sm tu-dim">{row.path} · {detail}</span>
</div>

<style>
  .row {
    display: grid;
    grid-template-columns: 26px minmax(0, 1fr) auto;
    gap: var(--sp-2) var(--sp-12);
    align-items: center;
    padding: var(--sp-10) var(--sp-14);
    border-top: 1px dashed var(--border);
    border-left: 2px solid transparent;
  }

  .row.pinned {
    background: var(--panel2);
    border-left-color: var(--textDim);
  }

  .glyph {
    grid-row: span 2;
    color: var(--textDim);
  }

  .glyph.missing,
  .missing-tag {
    color: var(--sig-reject);
  }

  .dim {
    color: var(--textDim);
  }

  .actions {
    grid-column: 3;
    grid-row: 1 / span 2;
    display: flex;
    gap: var(--sp-4);
  }

  .path {
    grid-column: 2;
    min-width: 0;
    overflow-wrap: anywhere;
  }
</style>
