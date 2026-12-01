<!-- "How settings stack" (screen 10): the three layers, lowest first, and where each one lives on
     this machine. -->
<script lang="ts">
  import { settings } from '../lib/state/settings.svelte';

  const layers = $derived([
    { n: 1, name: 'part default', where: 'in the editor' },
    { n: 2, name: 'user · this machine', where: settings.view?.user_path ?? '…' },
    {
      n: 3,
      name: 'project · shared',
      where: settings.view === null ? '…' : (settings.view.project_path ?? 'no project open'),
    },
  ]);
</script>

<div class="tu-window__body">
  {#each layers as layer (layer.n)}
    <div class="tu-prop">
      <span class="tu-mono tu-dim">{layer.n}</span>
      <span class="tu-prop__val">{layer.name}</span>
      <span class="tu-prop__type where tu-dim">{layer.where}</span>
    </div>
  {/each}
</div>

<style>
  .where {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
