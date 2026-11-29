<!-- Start's list (P14 §5.8, screen 09): search and the kind filter, the pinned projects, the recent
     ones with clear, and the drop zone. -->
<script lang="ts">
  import { onMount } from 'svelte';

  import Note from '../components/Note.svelte';
  import { failureText } from '../lib/ipc/client';
  import { onFolderDrop } from '../lib/ipc/drop';
  import { openProject, project } from '../lib/state/project.svelte';
  import {
    clearRecent,
    pinProject,
    removeProject,
    start,
    unpinProject,
  } from '../lib/state/start.svelte';
  import ProjectRow from './ProjectRow.svelte';
  import { KIND_FILTERS, visibleRows, type KindFilter } from './rows';

  let query = $state('');
  let filter = $state<KindFilter>('All');
  let hovering = $state(false);
  /** The time the rows measure their last open from; fixed while Start shows. */
  const now = Date.now();

  const pinned = $derived(visibleRows(start.view?.pinned ?? [], query, filter));
  const recent = $derived(visibleRows(start.view?.recent ?? [], query, filter));
  const listed = $derived((start.view?.pinned.length ?? 0) + (start.view?.recent.length ?? 0));

  const open = (path: string): void => void openProject(path);
  const toggle = (path: string, pin: boolean): void =>
    void (pin ? pinProject(path) : unpinProject(path));
  const remove = (path: string): void => void removeProject(path);

  // The first folder dropped opens; the others are left alone.
  onMount(() => {
    const listening = onFolderDrop((event) => {
      if (project.opening) {
        return;
      }
      hovering = event.type === 'enter' || event.type === 'over';
      if (event.type === 'drop') {
        const first = event.paths[0];
        if (first !== undefined) {
          open(first);
        }
      }
    }).catch((failure: unknown) => {
      start.error ??= `Dropping a folder does not work: ${failureText(failure)}`;
      return null;
    });
    return () => void listening.then((stop) => stop?.());
  });
</script>

<section class="tu-window list" aria-label="Projects">
  <div class="tu-tabbar"><div class="tu-tabbar__title">Projects</div></div>
  <div class="tu-window__bar bar">
    <label class="tu-input find">
      <span class="tu-input__icon" aria-hidden="true">~</span>
      <input
        type="text"
        aria-label="Find project"
        placeholder="find project or path"
        bind:value={query}
      />
    </label>
    <span class="tu-seg" role="group" aria-label="Project kind">
      {#each KIND_FILTERS as option (option)}
        <button
          class="tu-seg__opt"
          class:is-active={filter === option}
          type="button"
          aria-pressed={filter === option}
          onclick={() => (filter = option)}>{option}</button
        >
      {/each}
    </span>
  </div>
  <div class="tu-window__body">
    {#if project.error !== null}
      <Note alert>{project.error}</Note>
    {/if}
    {#if start.error !== null}
      <Note alert>{start.error}</Note>
    {/if}
    {#if pinned.length > 0}
      <div data-section="pinned">
        <div class="tu-section__head head">
          <span class="tu-label tu-label--sm tu-label--strong">Pinned</span>
        </div>
        {#each pinned as row (row.path)}
          <ProjectRow {row} pinned={true} {now} onopen={open} ontoggle={toggle} onremove={remove} />
        {/each}
      </div>
    {/if}
    {#if recent.length > 0}
      <div data-section="recent">
        <div class="tu-section__head head">
          <span class="tu-label tu-label--sm tu-label--strong">Recent</span>
          <button class="clear tu-section__more" type="button" onclick={() => void clearRecent()}
            >clear</button
          >
        </div>
        {#each recent as row (row.path)}
          <ProjectRow {row} pinned={false} {now} onopen={open} ontoggle={toggle} onremove={remove} />
        {/each}
      </div>
    {/if}
    {#if listed === 0 && start.view !== null}
      <Note>No projects yet. Create one, or open a folder.</Note>
    {:else if listed > 0 && pinned.length + recent.length === 0}
      <Note>No project matches.</Note>
    {/if}
    <div class="drop inst-body" class:hovering data-drop-zone>
      Drop a folder here to open it. A folder with a theos.toml opens as a project; any other folder
      can become one.
    </div>
  </div>
</section>

<style>
  .list {
    flex: 1 1 480px;
  }

  .bar {
    flex-wrap: wrap;
  }

  .find {
    flex: 1 1 200px;
  }

  .head {
    border-top: 1px solid var(--border);
  }

  .clear {
    background: transparent;
    border: 0;
    padding: 0;
    cursor: pointer;
  }

  .clear:hover {
    color: var(--text);
  }

  .drop {
    margin: auto var(--sp-14) var(--sp-14);
    padding: var(--sp-16);
    border: 1px dashed var(--border);
    text-align: center;
    color: var(--textDim);
  }

  .drop.hovering {
    border-color: var(--sig-attention);
    color: var(--text);
  }
</style>
