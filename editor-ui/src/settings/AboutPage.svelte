<!-- A line of the About page: the version and the paths of the three layers on this machine. -->
<script lang="ts">
  import type { AboutEntry } from '../lib/ipc/bindings';
  import Row from './Row.svelte';

  interface Props {
    /** The line. */
    entry: AboutEntry;
  }

  let { entry }: Props = $props();
</script>

<Row id={entry.label} name={entry.label} help={entry.value} />
