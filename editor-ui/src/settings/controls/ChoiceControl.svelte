<!-- One of a setting's choices, as a segmented control; picking one saves its stored value. -->
<script lang="ts">
  import Seg from '../../components/Seg.svelte';
  import type { ControlProps } from './types';

  let { entry, disabled, save }: ControlProps = $props();
  const choices = $derived(typeof entry.value_type === 'object' ? entry.value_type.choice : []);
  const options = $derived(
    choices.map((choice) => ({
      label: choice.label,
      active: choice.value === entry.value,
      disabled,
    })),
  );

  /** Saves the stored value of the choice labelled `label`. */
  function pick(label: string): void {
    const choice = choices.find((c) => c.label === label);
    if (choice !== undefined && choice.value !== entry.value) {
      void save(choice.value);
    }
  }
</script>

<Seg label={entry.label} {options} onselect={pick} />
