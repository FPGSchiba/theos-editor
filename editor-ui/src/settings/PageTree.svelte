<!-- The page tree (P14 §5.10, screen 10): the groups of the pages, the pages under them, and the
     number of settings of each page that differ from their default. The first group that has
     one page of its own name (About) is a single row. Following the settings starts here. -->
<script lang="ts">
  import { onMount } from 'svelte';

  import type { SettingsPage } from '../lib/ipc/bindings';
  import {
    currentPage,
    followSettings,
    pagesOf,
    settings,
    showPage,
  } from '../lib/state/settings.svelte';

  /** A group of pages, in the order the view gives them. */
  interface Group {
    name: string;
    pages: SettingsPage[];
  }

  const pages = $derived(pagesOf(settings.view));
  const groups = $derived(
    pages.reduce<Group[]>((all, page) => {
      const group = all.find((g) => g.name === page.group);
      if (group === undefined) {
        all.push({ name: page.group, pages: [page] });
      } else {
        group.pages.push(page);
      }
      return all;
    }, []),
  );
  const shown = $derived(currentPage()?.id);

  /** Whether the group is one row: its only page has the group's name. */
  const single = (group: Group): boolean =>
    group.pages.length === 1 && group.pages[0]?.title === group.name;

  onMount(followSettings);
</script>

<div class="tu-window__body">
  <nav class="tu-tree" aria-label="Settings pages">
    {#each groups as group (group.name)}
      {#if single(group)}
        {@const only = group.pages[0]}
        {#if only !== undefined}
          {@render page(only, true, 0)}
        {/if}
      {:else}
        <div class="tu-tree__row is-root"><span class="tu-tree__name">{group.name}</span></div>
        {#each group.pages as entry (entry.id)}
          {@render page(entry, false, 1)}
        {/each}
      {/if}
    {/each}
  </nav>
  <div class="foot data-xs tu-dim">numbers = settings changed from the default</div>
</div>

{#snippet page(entry: SettingsPage, root: boolean, depth: number)}
  <div
    class="tu-tree__row"
    class:is-root={root}
    class:is-entity={!root && shown === entry.id}
    class:is-selected={shown === entry.id}
    style:--depth={depth}
  >
    <button
      class="open"
      type="button"
      aria-current={shown === entry.id ? 'page' : undefined}
      onclick={() => showPage(entry.id)}><span class="tu-tree__name">{entry.title}</span></button
    >
    {#if entry.changed > 0}<span class="tu-tree__tag" data-changed>{entry.changed}</span>{/if}
  </div>
{/snippet}

<style>
  .open {
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font-family: var(--font-mono);
    font-size: inherit;
    line-height: inherit;
    font-weight: inherit;
    text-align: left;
    flex: 1;
    min-width: 0;
    cursor: pointer;
  }

  .foot {
    margin-top: auto;
    padding: var(--sp-8) var(--sp-10);
    border-top: 1px solid var(--border);
  }
</style>
