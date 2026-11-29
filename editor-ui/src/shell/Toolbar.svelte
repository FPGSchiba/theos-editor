<!-- The toolbar (P11 §5.8): the find field, Read / Write / Source, Open in graph, New record and
     Save. What is not built yet is disabled and names its phase. Read / Write / Source show and set
     the active record tab's mode (P12 §5.13). -->
<script lang="ts">
  import Button from '../components/Button.svelte';
  import Seg from '../components/Seg.svelte';
  import { commands } from '../lib/commands';
  import { keyLabel, type Os } from '../lib/keymap';
  import { activeMode, chooseMode } from '../parts/codex/editor/active.svelte';
  import type { Mode } from '../parts/codex/editor/session.svelte';
  import Find from './Find.svelte';

  interface Props {
    /** The OS, which picks the key label of Save. */
    os: Os;
  }

  let { os }: Props = $props();

  /** The mode each option of the Seg stands for. */
  const MODE_OF: Readonly<Record<string, Mode>> = { Read: 'read', Write: 'write', Source: 'source' };
  const CLOSED = 'Open a record to edit it';

  const mode = $derived(activeMode());
  const editable = $derived(commands['mode.write'].enabled());
  const modes = $derived([
    { label: 'Read', active: mode === 'read' },
    {
      label: 'Write',
      active: mode === 'write',
      disabled: !editable,
      title: editable ? keyLabel('mode.write', os) : CLOSED,
    },
    {
      label: 'Source',
      active: mode === 'source',
      disabled: !editable,
      title: editable ? keyLabel('mode.source', os) : CLOSED,
    },
  ]);

  function select(label: string): void {
    const chosen = MODE_OF[label];
    if (chosen !== undefined) {
      void chooseMode(chosen);
    }
  }
</script>

<div class="tu-toolbar">
  <Find />
  <span class="tu-divider"></span>
  <Seg label="Editor mode" options={modes} onselect={select} />
  <span class="tu-divider"></span>
  <Button variant="ghost" icon="⋈" disabled title="Open in graph arrives with P15"
    >Open in graph</Button
  >
  <span class="tu-spacer"></span>
  <Button variant="secondary" icon="+" disabled title="New record arrives with P12"
    >New record</Button
  >
  <Button variant="accent" disabled title="Saving arrives with P12"
    >Save {keyLabel('file.save', os)}</Button
  >
</div>
