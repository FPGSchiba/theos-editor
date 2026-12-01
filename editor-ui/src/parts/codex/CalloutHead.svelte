<!-- The head of a callout that is not a voice block: its label ("Design note" for a design remark,
     else the type), its title and a note's state. Read mode's `Callout` draws it, and Write mode
     mounts it as the widget of the callout's head line. -->
<script lang="ts">
  import type { RecordTarget } from '../../lib/record-key';
  import type { ViewInline } from '../../lib/ipc/bindings';
  import Inline from './Inline.svelte';

  interface Props {
    /** The callout's type in lower case, such as `design` or `note`. */
    name: string;
    /** The title after the marker. */
    title?: readonly ViewInline[];
    /** A note's state as written. */
    state?: string | null;
    /** Opens a chip's record. */
    onopen?: ((record: RecordTarget) => void) | undefined;
  }

  let { name, title = [], state = null, onopen }: Props = $props();
  const label = $derived(name === 'design' ? 'Design note' : name);
</script>

<div class="head">
  <span class="tu-label tu-label--xs">{label}</span>
  {#if title.length > 0}<span class="title"><Inline inlines={title} {onopen} /></span>{/if}
  {#if state !== null}<span class="tu-status" data-status={state}>{state}</span>{/if}
</div>

<style>
  .head {
    display: flex;
    align-items: center;
    gap: var(--sp-8);
  }

  .title {
    color: var(--text);
  }
</style>
