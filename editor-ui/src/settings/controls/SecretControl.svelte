<!-- A secret (CE-39.3): it never shows the value, only whether one is stored. Set… takes the new
     value in a field that is emptied once it is sent; Clear removes the stored one. Without a
     credential store (`secret_set` is null) the field is disabled and says why. -->
<script lang="ts">
  import type { ControlProps } from './types';

  let { entry, disabled, save, clear }: ControlProps = $props();
  const available = $derived(entry.secret_set !== null);
  const stored = $derived(entry.secret_set === true);
  let adding = $state(false);
  let draft = $state('');

  /** Sends the draft, then forgets it whether or not it was accepted. */
  async function submit(): Promise<void> {
    const value = draft;
    draft = '';
    if (value === '') {
      return;
    }
    if (await save(value)) {
      adding = false;
    }
  }

  /** Leaves the field without sending. */
  function cancel(): void {
    draft = '';
    adding = false;
  }
</script>

{#if !available}
  <label class="tu-input field">
    <input
      type="password"
      aria-label={entry.label}
      placeholder="no credential store on this computer"
      disabled
    />
  </label>
  <span class="tu-label tu-label--xs tu-dim">The OS credential store is not available.</span>
{:else if adding}
  <label class="tu-input field">
    <input
      type="password"
      aria-label={entry.label}
      autocomplete="off"
      placeholder="new value"
      {disabled}
      bind:value={draft}
      onkeydown={(event) => {
        if (event.key === 'Enter') {
          void submit();
        } else if (event.key === 'Escape') {
          cancel();
        }
      }}
    />
  </label>
  <button class="tu-btn tu-btn--secondary" type="button" {disabled} onclick={() => void submit()}
    >Save</button
  >
  <button class="tu-btn tu-btn--ghost" type="button" onclick={cancel}>Cancel</button>
{:else}
  <span class="tu-label tu-label--sm field" data-secret-state>{stored ? 'set' : 'not set'}</span>
  <button class="tu-btn tu-btn--secondary" type="button" {disabled} onclick={() => (adding = true)}
    >Set…</button
  >
  <button
    class="tu-btn tu-btn--ghost"
    type="button"
    disabled={disabled || !stored}
    onclick={() => void clear()}>Clear</button
  >
{/if}

<style>
  .field {
    flex: 1;
  }
</style>
