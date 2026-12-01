// The theme switch (P14 §5.7): `<html data-theme>` is the only thing it sets. The backend's init
// script leaves the saved choice in `window.__THEOS_THEME__` before any page script runs, `main.ts`
// applies it before the app mounts, and each `settings-changed` event applies the new choice, in
// every window. `system` follows the OS preference until another choice is made.

import { commands, type SettingsView } from '../ipc/bindings';
import { call } from '../ipc/client';
import { onSettingsChanged } from '../ipc/settings-events';

/** What the user picks: a theme, or the system's preference. */
export type ThemeChoice = 'grid-noir' | 'grid-light' | 'system';

/** The key of the theme among the settings. */
const THEME_KEY = 'appearance.theme';

/** The query that says the OS prefers light. */
const LIGHT_QUERY = '(prefers-color-scheme: light)';

declare global {
  interface Window {
    /** The saved choice, set by the backend's init script before any page script runs. */
    __THEOS_THEME__?: string;
  }
}

/** How many `settings-changed` events were applied: a read that started before one is stale. */
let eventsApplied = 0;

/** Stops following the media query of the `system` choice in force, when there is one. */
let stopSystem: (() => void) | null = null;

/** Whether `value` is a choice the switch knows. */
export function isThemeChoice(value: unknown): value is ThemeChoice {
  return value === 'grid-noir' || value === 'grid-light' || value === 'system';
}

/**
 * Applies `choice` to `root`. `system` resolves through the media query and follows its changes
 * until the next call; an explicit choice stops that.
 */
export function applyTheme(
  choice: ThemeChoice,
  root: Pick<HTMLElement, 'setAttribute'> = document.documentElement,
): void {
  stopSystem?.();
  stopSystem = null;
  if (choice !== 'system') {
    root.setAttribute('data-theme', choice);
    return;
  }
  const query = globalThis.matchMedia(LIGHT_QUERY);
  const set = (light: boolean): void => root.setAttribute('data-theme', light ? 'grid-light' : 'grid-noir');
  const onChange = (event: { matches: boolean }): void => set(event.matches);
  set(query.matches);
  query.addEventListener('change', onChange);
  stopSystem = () => query.removeEventListener('change', onChange);
}

/** The choice of a settings view, when it has a valid one. */
export function themeOf(view: SettingsView): ThemeChoice | null {
  for (const page of view.pages) {
    for (const row of page.rows) {
      if (row.kind === 'setting' && row.key === THEME_KEY && isThemeChoice(row.value)) {
        return row.value;
      }
    }
  }
  return null;
}

/** Applies the choice of the init script, `grid-noir` when it set none; call before mounting. */
export function applyInitialTheme(): void {
  const saved = window.__THEOS_THEME__;
  applyTheme(isThemeChoice(saved) ? saved : 'grid-noir');
}

/**
 * Reads the saved choice (`settings_theme`: no project, no secrets) from the backend and applies it: the init script's value is from the start
 * of the app, so a reload or a later window may hold an older one. A failure keeps the theme.
 */
export async function rereadTheme(): Promise<void> {
  const seen = eventsApplied;
  try {
    const choice = await call(commands.settingsTheme());
    // An event that came while the read was on its way is newer than the read.
    if (isThemeChoice(choice) && eventsApplied === seen) {
      applyTheme(choice);
    }
  } catch {
    // The init script's theme stays.
  }
}

/** Applies the theme of each `settings-changed`; returns what stops it. */
export function listenForSettings(): () => void {
  const listening = onSettingsChanged((view) => {
    const choice = themeOf(view);
    if (choice !== null) {
      eventsApplied += 1;
      applyTheme(choice);
    }
  }).catch(() => null);
  return () => void listening.then((stop) => stop?.());
}
