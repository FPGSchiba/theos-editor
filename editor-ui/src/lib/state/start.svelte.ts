// What Start shows (P14 §5.8): the pinned and recent projects as the app reads them from disk, the
// error of the last read, and whether the New project panel is open. The lists load when Start
// shows, and again after each change, so a row never shows what the app did not answer.

import { commands, type StartView } from '../ipc/bindings';
import { failureText } from '../ipc/client';
import { closeProject, project } from './project.svelte';

/** The state of Start. */
export interface StartState {
  /** The lists and the machine, or `null` until they are read. */
  view: StartView | null;
  /** Why the last read or change failed, or `null`. */
  error: string | null;
  /** Whether the New project panel is open. */
  panelOpen: boolean;
  /** What the main area shows: the projects, or Settings in the user scope (no project is open). */
  screen: 'projects' | 'settings';
}

/** Start's state. */
export const start = $state<StartState>({
  view: null,
  error: null,
  panelOpen: false,
  screen: 'projects',
});

/** Reads the lists again; a failure is kept in `error` and the lists stay as they were. */
export async function loadStart(): Promise<void> {
  try {
    start.view = await commands.startView();
    start.error = null;
  } catch (failure) {
    start.error = `The project lists could not be read: ${failureText(failure)}`;
  }
}

/** Runs a change of the lists, then reads them again. */
async function change(action: () => Promise<void>): Promise<void> {
  try {
    await action();
  } catch (failure) {
    start.error = `The project lists could not be changed: ${failureText(failure)}`;
    return;
  }
  await loadStart();
}

/** Pins the project in `path`. */
export const pinProject = (path: string): Promise<void> => change(() => commands.projectPin(path));

/** Unpins the project in `path`. */
export const unpinProject = (path: string): Promise<void> =>
  change(() => commands.projectUnpin(path));

/** Takes the project in `path` off both lists; the folder stays. */
export const removeProject = (path: string): Promise<void> =>
  change(() => commands.recentRemove(path));

/** Empties the recent list; pinned projects stay. */
export const clearRecent = (): Promise<void> => change(() => commands.recentClear());

/**
 * Opens the New project panel; an open project closes first, since Start is where the panel is.
 * When it does not close, the panel stays closed and `project.error` says why.
 */
export async function openNewProject(): Promise<void> {
  if (project.view !== null) {
    await closeProject();
    if (project.view !== null) {
      return;
    }
  }
  start.screen = 'projects';
  start.panelOpen = true;
}

/** Closes the New project panel. */
export function closeNewProject(): void {
  start.panelOpen = false;
}

/** Shows the projects in Start's main area. */
export function showStartProjects(): void {
  start.screen = 'projects';
}

/** Shows Settings in Start's main area: the user scope, since no project is open. */
export function openStartSettings(): void {
  start.screen = 'settings';
}
