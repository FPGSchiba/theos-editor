<!-- A setting (CE-39.1): its label, help and key, the control its value type picks from the map, and
     the layer its value comes from with "changed · reset" when it differs from the default. -->
<script lang="ts">
  import type { SettingEntry } from '../lib/ipc/bindings';
  import {
    clearSecret,
    lockedReason,
    resetSetting,
    saveSetting,
    scopeFor,
    settings,
  } from '../lib/state/settings.svelte';
  import { CONTROLS, controlKind } from './controls';
  import Row from './Row.svelte';

  interface Props {
    /** The setting. */
    entry: SettingEntry;
  }

  let { entry }: Props = $props();
  const kind = $derived(controlKind(entry.value_type));
  const Control = $derived(CONTROLS[kind]);
  /** A secret lives in the credential store, so a broken settings file does not lock it. */
  const locked = $derived(kind === 'secret' ? null : lockedReason(scopeFor(entry)));
</script>

<Row
  id={entry.key}
  name={entry.label}
  help={entry.help}
  code={entry.key}
  changed={entry.changed}
  problems={entry.problems}
  refused={settings.refused[entry.key]}
>
  {#snippet control()}
    <Control
      {entry}
      disabled={locked !== null}
      save={(value) => saveSetting(entry, value)}
      clear={() => clearSecret(entry)}
    />
  {/snippet}
  {#snippet scope()}
    <span data-layer>{entry.layer}</span>
    {#if entry.layer !== 'default' && kind !== 'secret'}
      <br />{#if entry.changed}changed ·{/if}
      <button class="reset data-xs" type="button" disabled={locked !== null} onclick={() => void resetSetting(entry)}
        >reset</button
      >
    {/if}
  {/snippet}
</Row>

<style>
  .reset {
    padding: 0;
    background: transparent;
    border: 0;
    color: var(--sig-info);
    cursor: pointer;
    text-decoration: underline;
  }

  .reset:disabled {
    color: var(--textMute);
    cursor: not-allowed;
  }
</style>
