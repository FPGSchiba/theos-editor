<!-- The editor's root: asks the app for its version and OS, opens the project named on the command
     line or the last one, syncs the project each time the window gets the focus back and each time
     the watcher says files changed on disk, asks before
     the window closes over unsaved changes, and draws the shell (P11 §5.9, P12 §5.7). -->
<script lang="ts">
  import { onMount } from 'svelte';

  import { failureText } from './lib/ipc/client';
  import { onWindowFocus } from './lib/ipc/focus';
  import { onCloseRequested } from './lib/ipc/window';
  import { loadApp } from './lib/state/app.svelte';
  import { startNativeMenu, syncNativeMenu } from './lib/state/native-menu.svelte';
  import {
    openInitialProject,
    project,
    reloadProject,
    watchProject,
  } from './lib/state/project.svelte';
  import { mayCloseWindow } from './parts/codex/editor/closing';
  import Shell from './shell/Shell.svelte';

  /** Loads the app's info and the first project; neither rejects, both keep their failure. */
  async function start(): Promise<void> {
    const [appFailure] = await Promise.all([loadApp(), openInitialProject()]);
    if (appFailure !== null) {
      project.error ??= appFailure;
    }
  }

  /** Syncs the open project when the window gets the focus back; the app limits it to once a second. */
  function onFocus(): void {
    if (!project.opening) {
      void reloadProject('focus');
    }
  }

  // The native menu (macOS) gets the model at start and again when it changes.
  $effect(() => {
    void syncNativeMenu();
  });

  onMount(() => {
    void start();
    const stopMenu = startNativeMenu();
    const listening = onWindowFocus(onFocus).catch((failure: unknown) => {
      project.error ??= `The editor cannot follow the window's focus: ${failureText(failure)}`;
      return null;
    });
    // Files changed on disk sync the project (P12 §5.8); the focus sync stays as a backstop.
    const watching = watchProject().catch((failure: unknown) => {
      project.error ??= `The editor cannot follow changes on disk: ${failureText(failure)}`;
      return null;
    });
    // The window asks before it closes over unsaved changes (P12 §5.7).
    const guarding = onCloseRequested(mayCloseWindow).catch((failure: unknown) => {
      project.error ??= `The editor cannot ask before the window closes: ${failureText(failure)}`;
      return null;
    });
    return () => {
      stopMenu();
      void listening.then((stop) => stop?.());
      void guarding.then((stop) => stop?.());
      void watching.then((stop) => stop?.());
    };
  });
</script>

<Shell />

<style>
  :global(html, body, #app) {
    height: 100%;
  }
</style>
