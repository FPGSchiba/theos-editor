<!-- A switch (`tu-toggle`) for a setting that is on or off; it saves when it flips. -->
<script lang="ts">
  import type { ControlProps } from './types';

  let { entry, disabled, save }: ControlProps = $props();
  const on = $derived(entry.value === true);
</script>

<button
  class="tu-toggle"
  class:is-on={on}
  type="button"
  role="switch"
  aria-checked={on}
  aria-label={entry.label}
  {disabled}
  onclick={() => void save(!on)}
>
  <span class="tu-toggle__track"></span>{on ? 'on' : 'off'}
</button>

<style>
  button {
    padding: 0;
    background: transparent;
    border: 0;
    cursor: pointer;
  }

  button:disabled {
    cursor: not-allowed;
  }
</style>
