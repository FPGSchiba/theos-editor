<!-- The editor's shell (P11 §5.6, screen 01): title bar, toolbar, rail, the work area with the
     active preset's dock tree, the status bar, the command palette, and the one key listener. -->
<script lang="ts">
  import { pageOf } from '../parts/codex/pages.svelte';
  import { activeKey, codexTabs } from '../parts/codex/tabs.svelte';
  import { presetFor } from '../parts/presets';
  import { claimsKeys, runCommand } from '../lib/commands';
  import { createAltTracker, decide } from '../lib/menubar-keys';
  import { focusBar, openMenu } from '../lib/menubar-model';
  import { menus, resolve } from '../lib/menus';
  import { nativeOwns } from '../lib/native-menu';
  import { activeEntry } from '../lib/rail';
  import { about } from '../lib/state/about.svelte';
  import { app } from '../lib/state/app.svelte';
  import { bar, enterBar, leaveBar } from '../lib/state/menubar.svelte';
  import { currentNativeModel } from '../lib/state/native-menu.svelte';
  import { palette } from '../lib/state/palette.svelte';
  import { notice } from '../lib/state/notice.svelte';
  import { settings } from '../lib/state/settings.svelte';
  import { start } from '../lib/state/start.svelte';
  import { activate, CODEX, dismissError, project } from '../lib/state/project.svelte';
  import About from './About.svelte';
  import Dialog from './Dialog.svelte';
  import Dock from './Dock.svelte';
  import ErrorBanner from './ErrorBanner.svelte';
  import Palette from './Palette.svelte';
  import Rail from './Rail.svelte';
  import StatusBar from './StatusBar.svelte';
  import TitleBar from './TitleBar.svelte';
  import Toolbar from './Toolbar.svelte';
  import Start from '../start/Start.svelte';

  const entry = $derived(
    project.view === null ? null : activeEntry(project.view.rail, project.active),
  );
  const preset = $derived(entry === null ? null : presetFor(entry));
  /** The path of the Codex's open record without `.md`, for the title bar. */
  const recordPath = $derived(
    preset?.id === CODEX
      ? (pageOf(activeKey())?.header.record.path?.replace(/\.md$/, '') ?? null)
      : null,
  );

  /** Whether Settings is what the work area shows: its preset, or Start's Settings screen. */
  const onSettings = $derived(
    project.view === null ? start.screen === 'settings' : preset?.id === 'settings',
  );
  /** The status bar's words while Settings shows (P14 §5.10). */
  const settingsStatus = $derived(
    onSettings ? `${settings.view?.changed ?? 0} changed from default · saved on change` : null,
  );

  /** The menus the in-window menu bar draws (Windows and Linux), from the command table. */
  const resolved = $derived(
    app.os === 'macos'
      ? []
      : resolve(menus, app.os, { view: project.view, active: project.active, tree: codexTabs.tree }),
  );
  /** The native menu (macOS) owns the keys it shows: the listener leaves them to it. */
  const accessKeys = menus.map((menu) => menu.accessKey);
  const alt = createAltTracker();

  /**
   * The editor's one key listener (P11 §5.11): a press that is a command's keys runs it, and the
   * webview's own use of those keys (reload, close, print) never happens, even while the command
   * is disabled. A held key (`repeat`) runs nothing. While the palette or the About popover is
   * open it is modal: only the palette's own keys toggle it. On Windows and Linux F10 focuses the
   * menu bar and Alt with an access letter opens its menu, unless the keymap owns the chord;
   * Alt pressed and released alone focuses it too (`onkeyup`).
   */
  function onkeydown(event: KeyboardEvent): void {
    if (event.isComposing) {
      return;
    }
    alt.down(event);
    const action = decide(event, app.os, accessKeys);
    if (action === null) {
      return;
    }
    if (action.kind === 'command' && !claimsKeys(action.id)) {
      return;
    }
    // The native menu owns the keys it shows. The event is left alone, not defaultPrevented: the
    // webview is the first responder in Cocoa and hands only unhandled keys on to the main menu,
    // so a prevented key might never reach the menu item.
    const native = currentNativeModel();
    if (native !== null && nativeOwns(native, event, app.os)) {
      return;
    }
    const modal = palette.open || about.open;
    // A command's keys are never the webview's (reload, print, close), modal or not. Only the bar's
    // keys stay the page's while a modal is open (an access letter types into the palette).
    if (action.kind === 'command' || !modal) {
      event.preventDefault();
    }
    if (event.repeat) {
      return;
    }
    if (action.kind === 'command') {
      if (!modal || action.id === 'palette.open') {
        leaveBar(false);
        runCommand(action.id);
      }
    } else if (!modal) {
      enterBar(action.kind === 'focus' ? focusBar() : openMenu(resolved, bar, action.menu));
    }
  }

  /** Alt pressed and released alone focuses the menu bar, or gives the focus back when it has it. */
  function onkeyup(event: KeyboardEvent): void {
    if (!alt.up(event) || app.os === 'macos' || palette.open || about.open) {
      return;
    }
    event.preventDefault();
    if (bar.active) {
      leaveBar(true);
    } else {
      enterBar(focusBar());
    }
  }
</script>

<svelte:window {onkeydown} {onkeyup} onpointerdown={() => alt.cancel()} onblur={() => alt.cancel()} />

<div class="tu-shell" class:start={project.view === null} data-os={app.os}>
  <TitleBar os={app.os} menus={resolved} view={project.view} preset={entry?.label ?? null} path={recordPath} />
  {#if project.view !== null}
    <Toolbar os={app.os} />
    <Rail entries={project.view.rail} active={entry?.id ?? project.active} onselect={activate} />
  {/if}
  <main class="tu-shell__work" class:stacked={project.view !== null && project.error !== null}>
    {#if project.view === null || preset === null}
      {#if !project.opening}
        <Start os={app.os} version={app.version} />
      {/if}
    {:else}
      {#if project.error !== null}
        <ErrorBanner text={project.error} ondismiss={dismissError} />
      {/if}
      {#key preset.id}
        <Dock split={preset.windows} />
      {/key}
    {/if}
  </main>
  <StatusBar
    version={app.version}
    view={project.view}
    preset={entry?.label ?? null}
    notice={notice.text}
    extra={settingsStatus}
  />
</div>
{#if palette.open}
  <Palette os={app.os} />
{/if}
{#if about.open}
  <About />
{/if}
<Dialog />

<style>
  .tu-shell {
    height: 100%;
  }

  .stacked {
    flex-direction: column;
  }

  /* Start has no toolbar and no rail: its work area fills the window under the title bar. */
  .tu-shell.start {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: var(--h-titlebar) minmax(0, 1fr) var(--h-statusbar);
  }
</style>
