<!-- "This machine" on Start (P14 §5.8, screen 09): what the computer has, as the app found it
     without a project open. A pip never stands alone: each has its words. -->
<script lang="ts">
  import type { MachineView } from '../lib/ipc/bindings';

  interface Props {
    /** What the machine has, or `null` until the app answered. */
    machine: MachineView | null;
  }

  let { machine }: Props = $props();

  /** A line: how it is marked, and what it says. */
  interface Line {
    signal: 'approve' | 'warn' | 'neutral';
    text: string;
  }

  const lines = $derived<Line[]>(
    machine === null
      ? []
      : [
          machine.git === null
            ? { signal: 'warn', text: 'git · not found' }
            : { signal: 'approve', text: `git ${machine.git} · found` },
          machine.comfyui === null
            ? { signal: 'neutral', text: 'ComfyUI · not configured' }
            : { signal: 'approve', text: `ComfyUI · ${machine.comfyui}` },
          { signal: machine.llm ? 'approve' : 'neutral', text: `LLM harness · ${machine.llm ? 'set up' : 'not set up'}` },
          {
            signal: machine.engine ? 'approve' : 'neutral',
            text: `engine extension · ${machine.engine ? 'installed' : 'not installed'}`,
          },
        ],
  );
</script>

<div class="machine" data-machine>
  <span class="tu-label tu-label--xs">This machine</span>
  {#each lines as line (line.text)}
    <span class="tu-statuspip"
      ><span class="tu-pip is-{line.signal}" aria-hidden="true"></span>{line.text}</span
    >
  {/each}
</div>

<style>
  .machine {
    margin-top: auto;
    padding: var(--sp-12) var(--sp-16) var(--sp-14);
    display: flex;
    flex-direction: column;
    gap: var(--sp-8);
  }
</style>
