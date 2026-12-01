<!-- The file of the scope shown (P14 §5.10): its path and where it is kept, and its text as the
     backend read it, with the lines of secrets hidden. Unknown keys show here too, since the form
     does not. -->
<script lang="ts">
  import { activeScope, settings } from '../lib/state/settings.svelte';

  const scope = $derived(activeScope());
  const view = $derived(settings.view);
  const path = $derived(scope === 'user' ? view?.user_path : view?.project_path);
  const raw = $derived(scope === 'user' ? view?.raw_user : view?.raw_project);
  const where = $derived(scope === 'user' ? 'on this computer only' : 'in git');
</script>

<div class="file">
  {#if view === null}
    <span class="tu-mono tu-dim data-sm">Reading the settings…</span>
  {:else if path === null || path === undefined}
    <span class="tu-mono tu-dim data-sm">No project is open, so there is no project file.</span>
  {:else}
    <span class="tu-mono tu-dim data-sm" data-file-path>{path} · {where}</span>
    <pre class="tu-code" data-file-text>{raw ?? '(the file does not exist yet)'}</pre>
  {/if}
</div>

<style>
  .file {
    padding: var(--sp-10);
    display: flex;
    flex-direction: column;
    gap: var(--sp-6);
    min-width: 0;
    overflow: auto;
  }

  pre {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
