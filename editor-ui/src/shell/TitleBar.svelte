<!-- The title bar (P11 §5.8, P51 §5.3): THEOS//EDITOR, the menu bar, the breadcrumb project ▸ open
     record ▸ layout, the validator pip and, on Windows and Linux, the window controls. macOS keeps
     its native traffic lights inset and has neither menu bar nor controls. The git pip comes with
     P46. Drag regions follow design/theos-ui/components/TitleBar. The record's path gets "•"
     while it has unsaved changes (P12 §5.7). -->
<script lang="ts">
  import Pip from '../components/Pip.svelte';
  import { validator } from '../lib/counts';
  import type { ProjectView } from '../lib/ipc/bindings';
  import { isMaximized, onMaximizedChange } from '../lib/ipc/window';
  import type { Os } from '../lib/keymap';
  import type { ResolvedMenu } from '../lib/menus';
  import { activeDirty } from '../parts/codex/editor/edit';
  import MenuBar from './MenuBar.svelte';
  import WindowControls from './WindowControls.svelte';

  interface Props {
    /** The OS the app runs on: it picks the window controls or the macOS inset. */
    os: Os;
    /** The menus of the menu bar; Windows and Linux draw them in the title bar. */
    menus: ResolvedMenu[];
    /** The open project, or `null`. */
    view: ProjectView | null;
    /** The label of the active preset. */
    preset: string | null;
    /** The path of the open record without `.md`, when one is open. */
    path?: string | null;
  }

  let { os, menus, view, preset, path = null }: Props = $props();
  const pip = $derived(view === null ? null : validator(view));
  const mac = $derived(os === 'macos');
  /** Whether the open record has unsaved changes: its path gets "•" (P12 §5.7). */
  const dirty = $derived(path !== null && activeDirty());
  let maximized = $state(false);

  // The window's maximized state, for the controls and `is-maximized`; macOS has no controls.
  $effect(() => {
    if (mac) {
      return;
    }
    let unlisten: (() => void) | undefined;
    let gone = false;
    const set = (value: boolean): void => {
      maximized = value;
    };
    isMaximized().then(set, () => undefined);
    onMaximizedChange(set).then(
      (off) => (gone ? off() : (unlisten = off)),
      () => undefined,
    );
    return () => {
      gone = true;
      unlisten?.();
    };
  });
</script>

{#snippet brand()}
  <span class="tu-titlebar__brand" data-tauri-drag-region="false"
    ><span class="tu-mark" role="img" aria-label="Theos"></span>THEOS//EDITOR</span
  >
{/snippet}

{#snippet breadcrumb()}
  <div class="tu-titlebar__drag" data-tauri-drag-region="deep">
    {#if view !== null}
      <span>{view.name}</span>
      {#if path !== null}
        <span class="tu-titlebar__sep">▸</span><span>{path}{dirty ? ' •' : ''}</span>
      {/if}
      {#if preset !== null}
        <span class="tu-titlebar__sep">▸</span><span class="tu-titlebar__preset">layout · {preset}</span>
      {/if}
    {/if}
  </div>
{/snippet}

{#snippet statusPip()}
  {#if pip !== null}
    <Pip signal={pip.signal} label={pip.text} />
  {/if}
{/snippet}

{#if mac}
  <header class="tu-titlebar tu-titlebar--mac" data-tauri-drag-region>
    <div class="tu-titlebar__left" data-tauri-drag-region="deep">
      <span class="tu-titlebar__inset" aria-hidden="true"></span>
      {@render brand()}
    </div>
    {@render breadcrumb()}
    <div class="tu-titlebar__right" data-tauri-drag-region="deep">
      {@render statusPip()}
    </div>
  </header>
{:else}
  <header
    class="tu-titlebar tu-titlebar--frameless"
    class:is-maximized={maximized}
    data-tauri-drag-region
  >
    {@render brand()}
    <MenuBar {menus} />
    {@render breadcrumb()}
    {@render statusPip()}
    <WindowControls {maximized} />
  </header>
{/if}

<style>
  /* Window chrome text is never selectable. */
  .tu-titlebar {
    -webkit-user-select: none;
    user-select: none;
  }
</style>
