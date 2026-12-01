<!-- A callout that is not a voice block (P11 §5.8): a design remark, a note with its state, or a
     callout of another type, each with its label and its blocks. Plain props, so a CodeMirror
     widget can mount it. -->
<script lang="ts">
  import type { RecordTarget } from '../../lib/record-key';
  import type { ViewInline, ViewNode } from '../../lib/ipc/bindings';
  import Body from './Body.svelte';
  import CalloutHead from './CalloutHead.svelte';

  interface Props {
    /** The callout's type in lower case, such as `design` or `note`. */
    name: string;
    /** The title after the marker. */
    title?: readonly ViewInline[];
    /** A note's state as written. */
    state?: string | null;
    /** The blocks. */
    nodes: readonly ViewNode[];
    /** Opens a chip's record. */
    onopen?: ((record: RecordTarget) => void) | undefined;
  }

  let { name, title = [], state = null, nodes, onopen }: Props = $props();
</script>

<aside class="callout" data-callout={name}>
  <CalloutHead {name} {title} {state} {onopen} />
  <div class="tu-note"><Body {nodes} {onopen} /></div>
</aside>

<style>
  .callout {
    display: flex;
    flex-direction: column;
    gap: var(--sp-6);
    padding: var(--sp-8) var(--sp-12);
    border: 1px dashed var(--border);
    background: var(--panel);
  }

  .tu-note > :global(*) {
    margin: 0;
  }
</style>
