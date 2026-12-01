// What the Settings screen shows and does (P14 §5.10): the view the backend built (the UI never
// reads TOML), the page, the search and the scope picked, and the writes. Every write saves at
// once; a refused one keeps its reason under its row and leaves the view as it was. The view is
// read again after each write and replaced by each `settings-changed` event.

import {
  commands,
  type Scope,
  type SettingEntry,
  type SettingsPage,
  type SettingsView,
  type SettingValue,
} from '../ipc/bindings';
import { call, failureText, IpcFailure } from '../ipc/client';
import { onSettingsChanged } from '../ipc/settings-events';

/** The state of the Settings screen. */
export interface SettingsState {
  /** The pages and values, or `null` until they are read. */
  view: SettingsView | null;
  /** Why the last read failed, or `null`. */
  error: string | null;
  /** The id of the page shown; a page the view lacks shows the first one. */
  page: string;
  /** What the search field holds. */
  query: string;
  /** The file writes and the raw file panel go to. */
  scope: Scope;
  /** The reason a row's last write was refused, by the setting's key or the rule's id. */
  refused: Record<string, string>;
}

/** The Settings screen's state. */
export const settings = $state<SettingsState>({
  view: null,
  error: null,
  page: '',
  query: '',
  scope: 'user',
  refused: {},
});

/** The number of the last read; the answer of an older one is dropped. */
let latest = 0;

/** Reads the view again; a failure is kept in `error` and the view stays as it was. */
export async function loadSettings(): Promise<void> {
  const ticket = ++latest;
  try {
    const view = await call(commands.settingsView());
    if (ticket === latest) {
      settings.view = view;
      settings.error = null;
    }
  } catch (failure) {
    if (ticket === latest) {
      settings.error = `The settings could not be read: ${failureText(failure)}`;
    }
  }
}

/**
 * Follows the backend's `settings-changed` events and reads the view; returns what stops it. A
 * failure to listen is kept in `error`: the screen still works, it just reads after each write.
 */
export function followSettings(): () => void {
  void loadSettings();
  const listening = onSettingsChanged((view) => {
    latest += 1;
    settings.view = view;
    settings.error = null;
  }).catch((failure: unknown) => {
    settings.error = `Changes of the settings are not followed: ${failureText(failure)}`;
    return null;
  });
  return () => void listening.then((stop) => stop?.());
}

/** The pages of the view, in display order. */
export function pagesOf(view: SettingsView | null): readonly SettingsPage[] {
  return view?.pages ?? [];
}

/** The page shown: the one picked, else the first. */
export function currentPage(): SettingsPage | null {
  const pages = pagesOf(settings.view);
  return pages.find((page) => page.id === settings.page) ?? pages[0] ?? null;
}

/** Shows the page `id`, with the search of the page before it cleared. */
export function showPage(id: string): void {
  settings.page = id;
  settings.query = '';
}

/** Whether a project is open, which is when the project file exists to show and write. */
export function hasProject(): boolean {
  return (settings.view?.project_path ?? null) !== null;
}

/** The scope in use: the one picked, and the user's while no project is open. */
export function activeScope(): Scope {
  return settings.scope === 'project' && !hasProject() ? 'user' : settings.scope;
}

/** Picks the file writes and the raw file panel go to. */
export function pickScope(scope: Scope): void {
  settings.scope = scope;
}

/** Why the file of `scope` is not used, or `null`. */
export function problemOf(scope: Scope): string | null {
  const view = settings.view;
  return (scope === 'user' ? view?.user_problem : view?.project_problem) ?? null;
}

/** The reason controls writing to `scope` are disabled, or `null` when they work. */
export function lockedReason(scope: Scope): string | null {
  const problem = problemOf(scope);
  return problem === null
    ? null
    : `The ${scope} settings file is not used until it is fixed: ${problem}`;
}

/**
 * Runs a write under `key`. On success the reason of an earlier refusal goes and the view is read
 * again; on failure the reason is kept (a stale view is read again too). Resolves to whether it worked.
 */
async function write(key: string, action: () => Promise<unknown>): Promise<boolean> {
  try {
    await action();
  } catch (failure) {
    settings.refused[key] = failureText(failure);
    if (failure instanceof IpcFailure && failure.kind === 'stale') {
      await loadSettings();
    }
    return false;
  }
  delete settings.refused[key];
  await loadSettings();
  return true;
}

/**
 * The file a write of `entry` goes to: the only layer it allows, else the scope shown. A setting
 * that lives in one layer is written there whatever "Showing" says.
 */
export function scopeFor(entry: SettingEntry): Scope {
  switch (entry.layers) {
    case 'user_only':
      return 'user';
    case 'project_only':
      return 'project';
    case 'both':
      return activeScope();
  }
}

/** Saves `value` for the setting `entry` in the file `scopeFor` picks; a secret goes to the credential store. */
export function saveSetting(entry: SettingEntry, value: SettingValue): Promise<boolean> {
  if (entry.value_type === 'secret') {
    return write(entry.key, () =>
      call(commands.secretSet(entry.key, typeof value === 'string' ? value : '')),
    );
  }
  // Clearing a text or folder field removes the value, so no empty text is saved.
  if (value === '' && (entry.value_type === 'text' || entry.value_type === 'folder')) {
    return write(entry.key, () => call(commands.settingsReset(scopeFor(entry), entry.key)));
  }
  return write(entry.key, () => call(commands.settingsSet(scopeFor(entry), entry.key, value)));
}

/** Removes the value of the setting `entry` from the file its value comes from. */
export function resetSetting(entry: SettingEntry): Promise<boolean> {
  const scope: Scope = entry.layer === 'project' ? 'project' : 'user';
  return write(entry.key, () => call(commands.settingsReset(scope, entry.key)));
}

/** Removes the secret `entry` from the credential store. */
export function clearSecret(entry: SettingEntry): Promise<boolean> {
  return write(entry.key, () => call(commands.secretClear(entry.key)));
}

/** Removes the severity of the rule `id` from the project file, so its default shows again. */
export function resetRule(id: string): Promise<boolean> {
  return write(id, () => call(commands.settingsRuleReset(id)));
}

/** Sets the severity of the rule `id` in the project file. */
export function saveRule(id: string, severity: string): Promise<boolean> {
  return write(id, () => call(commands.settingsRule(id, severity)));
}

/** Opens the settings file of the scope in use with the OS's default app. */
export async function openSettingsFile(): Promise<void> {
  try {
    await call(commands.settingsOpenFile(activeScope()));
    settings.error = null;
  } catch (failure) {
    settings.error = `The settings file could not be opened: ${failureText(failure)}`;
  }
}
