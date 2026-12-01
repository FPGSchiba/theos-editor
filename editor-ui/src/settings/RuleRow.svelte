<!-- A validation rule (CE-39.2): a configurable one has Error and Warning; a guardrail says "always
     blocks" and a fixed rule says "fixed", and neither has a control at all, so there is no Off
     and no Warning to pick. Severities are written to the project file. -->
<script lang="ts">
  import Seg from '../components/Seg.svelte';
  import type { RuleEntry } from '../lib/ipc/bindings';
  import {
    hasProject,
    lockedReason,
    resetRule,
    saveRule,
    settings,
  } from '../lib/state/settings.svelte';
  import Row from './Row.svelte';

  interface Props {
    /** The rule. */
    entry: RuleEntry;
  }

  let { entry }: Props = $props();

  /** The severities as the control shows them. */
  const label = (severity: string): string =>
    severity.charAt(0).toUpperCase() + severity.slice(1);
  const reason = $derived(
    hasProject() ? lockedReason('project') : 'Rule severities are saved in the project file: open a project',
  );
  const options = $derived(
    entry.choices.map((severity) => ({
      label: label(severity),
      active: severity === entry.severity,
      disabled: reason !== null,
      ...(reason === null ? {} : { title: reason }),
    })),
  );

  /** Saves the severity labelled `picked`. */
  function pick(picked: string): void {
    const severity = entry.choices.find((choice) => label(choice) === picked);
    if (severity !== undefined && severity !== entry.severity) {
      void saveRule(entry.id, severity);
    }
  }
</script>

<Row
  id={entry.id}
  name={entry.id}
  help={`${entry.group} · ${entry.class}`}
  changed={entry.changed}
  problems={entry.problems}
  refused={settings.refused[entry.id]}
>
  {#snippet control()}
    {#if entry.class === 'configurable'}
      <Seg label={`Severity of ${entry.id}`} {options} onselect={pick} />
    {:else if entry.class === 'guardrail'}
      <span class="tu-label tu-label--sm" data-fixed>always blocks</span>
    {:else}
      <span class="tu-label tu-label--sm tu-dim" data-fixed>fixed · {entry.severity}</span>
    {/if}
  {/snippet}
  {#snippet scope()}
    <span data-layer>{entry.layer}</span>
    {#if entry.layer === 'project' && entry.class === 'configurable'}
      <br />{#if entry.changed}changed ·{/if}
      <button
        class="reset data-xs"
        type="button"
        disabled={reason !== null}
        onclick={() => void resetRule(entry.id)}>reset</button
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
