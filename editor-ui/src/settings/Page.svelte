<!-- The page window's body (P14 §5.10, screen 10): the top bar (search with `@modified`, which
     file writes go to, Open settings.toml), the page's title, and its rows. Rules come in
     sections by group; the rest is a flat list. Each row saves when its control changes. -->
<script lang="ts">
  import Note from '../components/Note.svelte';
  import Seg from '../components/Seg.svelte';
  import type { SettingsRow } from '../lib/ipc/bindings';
  import {
    activeScope,
    currentPage,
    hasProject,
    openSettingsFile,
    pickScope,
    problemOf,
    settings,
  } from '../lib/state/settings.svelte';
  import AboutPage from './AboutPage.svelte';
  import { filterRows, MODIFIED } from './filter';
  import GeneratorRow from './GeneratorRow.svelte';
  import RuleRow from './RuleRow.svelte';
  import SettingRow from './SettingRow.svelte';

  const page = $derived(currentPage());
  const rows = $derived(filterRows(page?.rows ?? [], settings.query));
  const scope = $derived(activeScope());
  const scopes = $derived([
    { label: 'User', active: scope === 'user' },
    {
      label: 'Project',
      active: scope === 'project',
      disabled: !hasProject(),
      ...(hasProject() ? {} : { title: 'No project is open' }),
    },
  ]);
  /** The files that are not used, each with its words. */
  const broken = $derived(
    (['user', 'project'] as const).flatMap((which) => {
      const problem = problemOf(which);
      return problem === null ? [] : [`The ${which} settings file is not used: ${problem}`];
    }),
  );

  /** The section a row sits in: a rule's group, else none. */
  const sectionOf = (row: SettingsRow): string => (row.kind === 'rule' ? row.group : '');

  /** The rows in runs of one section, in order. */
  const sections = $derived(
    rows.reduce<Array<{ name: string; rows: SettingsRow[] }>>((runs, row) => {
      const name = sectionOf(row);
      const last = runs.at(-1);
      if (last !== undefined && last.name === name) {
        last.rows.push(row);
      } else {
        runs.push({ name, rows: [row] });
      }
      return runs;
    }, []),
  );

  /** The key a row is drawn by. */
  const keyOf = (row: SettingsRow): string => {
    switch (row.kind) {
      case 'setting':
        return row.key;
      case 'about':
        return row.label;
      default:
        return row.id;
    }
  };
</script>

<div class="tu-window__bar bar">
  <label class="tu-input find">
    <span class="tu-input__icon" aria-hidden="true">~</span>
    <input
      type="text"
      aria-label="Search settings"
      placeholder="search settings   {MODIFIED}"
      bind:value={settings.query}
    />
  </label>
  <span class="tu-label tu-label--xs">Showing</span>
  <Seg
    label="Showing"
    options={scopes}
    onselect={(label) => pickScope(label === 'Project' ? 'project' : 'user')}
  />
  <span class="tu-spacer"></span>
  <button class="tu-btn tu-btn--ghost" type="button" onclick={() => void openSettingsFile()}
    >Open settings.toml</button
  >
</div>
<div class="tu-window__body">
  <div class="page" data-settings-page={page?.id}>
    {#if settings.error !== null}
      <Note alert>{settings.error}</Note>
    {/if}
    {#each broken as text (text)}
      <Note alert>{text}</Note>
    {/each}
    {#if page === null}
      {#if settings.error === null}<Note>Reading the settings…</Note>{/if}
    {:else}
      <div class="head">
        <div class="tu-row">
          <span class="inst-heading">{page.title}</span>
          <span class="tu-spacer"></span>
          <span class="tu-mono tu-dim data-xs">{page.group}</span>
        </div>
      </div>
      {#each page.problems as problem (problem)}
        <Note alert>{problem}</Note>
      {/each}
      {#if rows.length === 0}
        <Note>No setting of this page matches the search.</Note>
      {/if}
      {#each sections as section, index (index)}
        {#if section.name !== ''}
          <div class="tu-section__head">
            <span class="tu-label tu-label--sm tu-label--strong">{section.name}</span>
          </div>
        {/if}
        {#each section.rows as row (keyOf(row))}
          {#if row.kind === 'setting'}
            <SettingRow entry={row} />
          {:else if row.kind === 'rule'}
            <RuleRow entry={row} />
          {:else if row.kind === 'generator'}
            <GeneratorRow entry={row} />
          {:else}
            <AboutPage entry={row} />
          {/if}
        {/each}
      {/each}
    {/if}
  </div>
</div>

<style>
  .bar {
    flex-wrap: wrap;
  }

  .find {
    flex: 1 1 160px;
    min-width: 0;
  }

  .page {
    container-type: inline-size;
  }

  .head {
    padding: var(--sp-16) var(--sp-16) var(--sp-12);
    border-bottom: 1px solid var(--border);
  }
</style>
