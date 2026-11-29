// The native macOS menu (P51 §5.4): the UI sends it the model it resolves from the command table
// and the keymap, at start and again whenever that model changes (a project opens and the Layout
// submenu is its rail), and runs the command a click on it names.

import { codexTabs } from '../../parts/codex/tabs.svelte';
import { commands, runCommand } from '../commands';
import { commands as ipc, type MenuModel } from '../ipc/bindings';
import { call, failureText } from '../ipc/client';
import { onMenuCommand } from '../ipc/menu';
import type { CommandId } from '../keymap';
import { menus, resolve } from '../menus';
import { toMenuModel } from '../native-menu';
import { about } from './about.svelte';
import { app } from './app.svelte';
import { palette } from './palette.svelte';
import { project } from './project.svelte';

/** The model of the native menu for the app's state now: the macOS menus, resolved. */
export function nativeModel(): MenuModel {
  return toMenuModel(
    resolve(menus, 'macos', { view: project.view, active: project.active, tree: codexTabs.tree }),
  );
}

/** The native menu's model while the app runs on macOS, else `null`; computed once for all readers. */
const model = $derived(app.os === 'macos' ? nativeModel() : null);

/** The model of the native menu now, or `null` off macOS. */
export function currentNativeModel(): MenuModel | null {
  return model;
}

/** Whether `id` is a command of the table. */
function isCommand(id: string): id is CommandId {
  return Object.hasOwn(commands, id);
}

/**
 * Runs the command a native menu click names. The palette and the About popover are modal, as
 * for keys: only the palette's own command gets through them.
 */
export function runNativeCommand(id: string): void {
  if (!isCommand(id)) {
    return;
  }
  const modal = palette.open || about.open;
  if (!modal || id === 'palette.open') {
    runCommand(id);
  }
}

/** The model Rust has, as JSON, or `null` before the first one. */
let sent: string | null = null;

/**
 * Sends the model to Rust when it differs from the one Rust has: on macOS only. Called in an
 * effect it runs again each time the model's inputs change (a project opens and the Layout
 * submenu is its rail), and sends only when the model itself did. A failure shows as the
 * project's error banner and the next call tries again.
 */
export async function syncNativeMenu(): Promise<void> {
  if (model === null) {
    return;
  }
  const json = JSON.stringify(model);
  if (json === sent) {
    return;
  }
  sent = json;
  try {
    await call(ipc.menuSet(JSON.parse(json) as MenuModel));
  } catch (failure) {
    sent = null;
    project.error ??= `The native menu was not set: ${failureText(failure)}`;
  }
}

/**
 * Starts listening to the native menu: the commands its clicks name run. Returns the function
 * that stops it. Nothing sends the model here; `syncNativeMenu` does.
 */
export function startNativeMenu(): () => void {
  let unlisten: (() => void) | null = null;
  let stopped = false;
  onMenuCommand(runNativeCommand)
    .then((stop) => {
      if (stopped) {
        stop();
      } else {
        unlisten = stop;
      }
    })
    .catch((failure: unknown) => {
      project.error ??= `The editor cannot follow the native menu: ${failureText(failure)}`;
    });
  return () => {
    sent = null;
    stopped = true;
    unlisten?.();
  };
}
