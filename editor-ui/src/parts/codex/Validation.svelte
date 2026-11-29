<!-- Validation (P11 §5.8): the open record's findings, errors first, each with its severity
     glyph, message and rule (`tu-val`). P11 shows findings only; rules have no pass messages.
     While the record has unsaved changes the list is the draft's (P12 §5.5), each row marked
     "unsaved"; a click puts the caret on the finding's range. -->
<script lang="ts">
  import Note from '../../components/Note.svelte';
  import Spoken from '../../components/Spoken.svelte';
  import type { DraftFinding, Finding, Severity } from '../../lib/ipc/bindings';
  import { draftOf } from './editor/draft.svelte';
  import { sessionOf, setMode } from './editor/session.svelte';
  import { pageOf } from './pages.svelte';
  import { activeKey } from './tabs.svelte';

  /** The `tu-val` severity of each finding severity, in the order they are listed. */
  const SEVERITIES: Record<Severity, string> = { error: 'error', warning: 'warn' };
  const ORDER = Object.keys(SEVERITIES);

  const page = $derived(pageOf(activeKey()));
  const session = $derived.by(() => {
    const key = activeKey();
    return key === null ? undefined : sessionOf(key);
  });
  /** The draft's findings while the buffer has unsaved changes and a draft of it is in. */
  const unsaved = $derived.by(() => {
    const key = activeKey();
    return session?.dirty === true && key !== null ? (draftOf(key)?.findings ?? null) : null;
  });
  const findings: readonly (Finding | DraftFinding)[] = $derived(
    [...(unsaved ?? page?.findings ?? [])].sort((a, b) => rank(a) - rank(b)),
  );

  /** Where `finding`'s severity sorts. */
  function rank(finding: Finding | DraftFinding): number {
    return ORDER.indexOf(finding.severity);
  }

  /** The line of a saved finding. */
  function lineOf(finding: Finding | DraftFinding): number | null {
    return 'line' in finding ? finding.line : null;
  }

  /** Puts the caret on the range of an unsaved finding, in Write mode when the tab was in Read. */
  function reveal(finding: Finding | DraftFinding): void {
    const view = session?.view;
    const key = activeKey();
    if (unsaved === null || !('range' in finding) || finding.range === null || !view || key === null) {
      return;
    }
    if (session?.mode === 'read') {
      setMode(key, 'write');
    }
    view.dispatch({ selection: { anchor: finding.range.from }, scrollIntoView: true });
    view.focus();
  }
</script>

{#snippet row(finding: Finding | DraftFinding, isUnsaved: boolean)}
  <span class="tu-val__sev"><Spoken>{finding.severity}</Spoken></span>
  <span class="tu-val__msg">{finding.message}</span>
  <div class="tu-val__meta">
    <span class="tu-val__rule">{finding.rule}</span>
    {#if isUnsaved}<span class="unsaved">unsaved</span>{/if}
    {#if lineOf(finding) !== null}<span>line {lineOf(finding)}</span>{/if}
  </div>
{/snippet}

<div class="tu-window__body">
  {#if page === null}
    <Note>The open record's findings.</Note>
  {:else}
    {#each findings as finding, index (index)}
      {#if unsaved !== null}
        <div
          class="tu-val tu-instrument"
          data-sev={SEVERITIES[finding.severity]}
          data-unsaved
          role="button"
          tabindex="0"
          onclick={() => reveal(finding)}
          onkeydown={(event) => {
            if (event.key === 'Enter' || event.key === ' ') {
              event.preventDefault();
              reveal(finding);
            }
          }}
        >
          {@render row(finding, true)}
        </div>
      {:else}
        <div class="tu-val tu-instrument" data-sev={SEVERITIES[finding.severity]}>
          {@render row(finding, false)}
        </div>
      {/if}
    {:else}
      <Note>No findings on this record.</Note>
    {/each}
  {/if}
</div>

<style>
  .unsaved {
    color: var(--textDim);
  }

  [data-unsaved] {
    cursor: pointer;
  }

  .tu-val:first-child {
    border-top: 0;
  }
</style>
