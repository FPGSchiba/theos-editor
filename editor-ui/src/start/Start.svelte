<!-- Start (P14 §5.8-§5.10, screen 09): the work area while no project is open. The side column has
     the actions, the sections and this machine; the list has the pinned and recent projects; the
     New project panel is the right column while it is open. What is not built says "later". -->
<script lang="ts">
  import { onDestroy, onMount } from 'svelte';

  import { commands, runCommand } from '../lib/commands';
  import { keyLabel, type Os } from '../lib/keymap';
  import { loadStart, openStartSettings, showStartProjects, start } from '../lib/state/start.svelte';
  import Settings from '../settings/Settings.svelte';
  import MachinePanel from './MachinePanel.svelte';
  import NewProject from './NewProject.svelte';
  import ProjectList from './ProjectList.svelte';

  interface Props {
    /** The OS, which picks Ctrl or ⌘ for the key of Open folder. */
    os: Os;
    /** The app's version; empty until the app answered. */
    version: string;
  }

  let { os, version }: Props = $props();

  onMount(() => {
    void loadStart();
  });

  // The next Start shows the projects again, not the Settings the last one left.
  onDestroy(showStartProjects);
</script>

<div class="start" data-start>
  <section class="tu-window side" aria-label="Start">
    <div class="tu-window__body">
      <div class="brand">
        <span class="mark tu-mono" aria-hidden="true">◈</span>
        <span class="inst-heading">THEOS//EDITOR</span>
        <span class="tu-mono tu-dim data-sm"
          >{version === '' ? '' : `v${version} · `}content build</span
        >
      </div>
      <div class="actions">
        <button
          class="tu-btn tu-btn--primary tu-btn--block tu-btn--lg"
          type="button"
          disabled={!commands['project.new'].enabled()}
          onclick={() => runCommand('project.new')}
          ><span class="tu-btn__icon" aria-hidden="true">+</span>New project</button
        >
        <button
          class="tu-btn tu-btn--secondary tu-btn--block"
          type="button"
          disabled={!commands['project.open'].enabled()}
          onclick={() => runCommand('project.open')}
          >Open folder… <span class="tu-mono tu-dim">{keyLabel('project.open', os)}</span></button
        >
        <button
          class="tu-btn tu-btn--secondary tu-btn--block"
          type="button"
          disabled
          title="Cloning from git arrives later">Clone from git… <span class="tu-dim">later</span></button
        >
      </div>
      <nav class="sections" aria-label="Start sections">
        <button
          class="nav tu-label"
          class:is-active={start.screen === 'projects'}
          type="button"
          aria-current={start.screen === 'projects' ? 'page' : undefined}
          onclick={showStartProjects}><span class="tu-mono" aria-hidden="true">◈</span>Projects</button
        >
        <button class="nav tu-label" type="button" disabled title="Extensions arrive later"
          ><span class="tu-mono" aria-hidden="true">⊞</span>Extensions <span class="tu-mute">later</span></button
        >
        <button
          class="nav tu-label"
          class:is-active={start.screen === 'settings'}
          type="button"
          aria-current={start.screen === 'settings' ? 'page' : undefined}
          onclick={openStartSettings}><span class="tu-mono" aria-hidden="true">≡</span>Settings</button
        >
        <button class="nav tu-label" type="button" disabled title="Learn arrives later"
          ><span class="tu-mono" aria-hidden="true">¶</span>Learn <span class="tu-mute">later</span></button
        >
      </nav>
      <MachinePanel machine={start.view?.machine ?? null} />
    </div>
  </section>
  {#if start.screen === 'settings'}
    <Settings />
  {:else}
    <ProjectList />
    {#if start.panelOpen}
      <NewProject />
    {/if}
  {/if}
</div>

<style>
  .start {
    flex: 1;
    min-width: 0;
    min-height: 0;
    max-width: 1340px;
    margin-inline: auto;
    display: flex;
    gap: var(--sp-4);
  }

  .side {
    flex: 0 1 270px;
    min-width: 240px;
  }

  .brand {
    padding: 22px var(--sp-16) 18px;
    display: flex;
    flex-direction: column;
    gap: var(--sp-10);
    border-bottom: 1px solid var(--border);
  }

  .mark {
    width: 30px;
    height: 30px;
    border: 2px solid var(--sig-attention);
    box-sizing: border-box;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--sig-attention);
  }

  .actions {
    padding: var(--sp-14) var(--sp-16);
    display: flex;
    flex-direction: column;
    gap: var(--sp-6);
    border-bottom: 1px solid var(--border);
  }

  .sections {
    padding: var(--sp-8) 0;
    display: flex;
    flex-direction: column;
    border-bottom: 1px solid var(--border);
  }

  .nav {
    display: flex;
    align-items: center;
    gap: var(--sp-10);
    width: 100%;
    padding: var(--sp-8) var(--sp-12);
    background: transparent;
    border: 0;
    border-left: 2px solid transparent;
    text-align: left;
    cursor: pointer;
  }

  .nav:disabled {
    cursor: not-allowed;
  }

  .nav:not(:disabled):hover {
    color: var(--text);
  }

  .nav.is-active {
    color: var(--sig-attention);
    border-left-color: var(--sig-attention);
    background: color-mix(in srgb, var(--sig-attention) 8%, transparent);
  }
</style>
