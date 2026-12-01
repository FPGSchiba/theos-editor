<!-- A generator (CE-39.4): its id, adapter and what it produces, the layer it comes from, and its
     status as the backend worked it out without running it. Read-only. -->
<script lang="ts">
  import type { GeneratorEntry, GeneratorState } from '../lib/ipc/bindings';
  import Row from './Row.svelte';

  interface Props {
    /** The generator. */
    entry: GeneratorEntry;
  }

  let { entry }: Props = $props();

  /** The status as words. */
  function statusText(status: GeneratorState): string {
    switch (status.kind) {
      case 'built_in':
        return 'built in';
      case 'unknown_builtin':
        return 'unknown builtin';
      case 'ready':
        return 'ready';
      case 'command_not_found':
        return `command not found: ${status.detail}`;
      case 'configured':
        return 'configured · checked when used';
      case 'invalid':
        return `invalid: ${status.detail}`;
    }
  }

  const good = $derived(
    entry.status.kind === 'built_in' ||
      entry.status.kind === 'ready' ||
      entry.status.kind === 'configured',
  );
  const adapter = $derived(entry.adapter === '' ? 'no adapter' : entry.adapter);
</script>

<Row
  id={entry.id}
  name={entry.id}
  help={`${adapter} · produces ${entry.produces.join(', ')}`}
  changed={entry.layer !== 'default'}
>
  {#snippet control()}
    <span class="tu-statuspip" data-status
      ><span class="tu-pip is-{good ? 'approve' : 'warn'}" aria-hidden="true"></span>{statusText(
        entry.status,
      )}</span
    >
    {#if entry.detail !== null}<span class="data-xs tu-dim">{entry.detail}</span>{/if}
  {/snippet}
  {#snippet scope()}
    <span data-layer>{entry.layer}</span>
  {/snippet}
</Row>
