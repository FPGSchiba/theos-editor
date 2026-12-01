// Page tests answer IPC from the recordings in e2e/ipc/ (P11 §5.12), which a Rust test writes
// from real answers of the commands. `replay(page, { os })` installs `mockIPC` before the app
// loads; each call is answered by the recording with the same `cmd` and deep-equal `args`. A call
// no recording answers fails the test, naming its cmd and args.
//
// Several recordings may share cmd and args (`project_sync-changed` and `project_sync-removed`).
// Then the one named in `use` answers, the one named last when several are; without one, the
// only recording with neither a `derived` key nor a `fixture` key (a call on another fixture
// project, such as `duplicate-id`); else the call is ambiguous and fails like an unmatched one.
// `app_info` is answered by `app_info-<os>`. A command named in `fail` rejects with the error
// value given there, so a test can show how the page handles a call that fails. A command named
// in `answer` (a plugin's command, such as the folder dialog's `plugin:dialog|open`, which no
// recording can hold) answers with the value given there. Events are mocked in the page:
// `emit(name, payload?)` sends one to the app's listeners, as the window's focus does. The window plugin's
// commands (`plugin:window|minimize`, `toggle_maximize`, `close`, `is_maximized`) are answered
// without a recording (`is_maximized` with `false`) and show in `calls`; `answer(cmd, value)` of
// the replay changes an answer from then on, so a test can maximize the window. A command named
// in `tolerate` (`record_draft`, which runs after every pause in typing) may be called with args no
// recording holds: such a call rejects with `{ kind: 'index', message: 'not recorded' }`, as a
// failing command would, instead of failing the test.
//
// The page's browser reports the same OS as `app_info` (`navigator.platform`: `Win32`, `MacIntel`,
// `Linux x86_64`), as the webview does in the app: CodeMirror reads its keys (Mod, Home, Ctrl+A)
// from it, and the app's OS before `app_info` answers. Without that, a test of Windows keys on a
// Mac runner would drive an editor that takes Ctrl for macOS's Control key. `browser` names
// another OS for a test that needs the two to differ.

import { readdirSync, readFileSync } from 'node:fs';
import { basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isDeepStrictEqual } from 'node:util';

import { expect, type Page } from '@playwright/test';
import { build } from 'vite';

import type { Answer } from './install-ipc-mock';

/** The OS the app says it runs on (`app_info`), which picks Ctrl or Cmd. */
export type Os = 'windows' | 'macos' | 'linux';

/**
 * The OS of the machine the tests run on. Its browser's own editing keys in a text field (Ctrl+Z,
 * Cmd+Z on macOS) are that OS's, whatever `navigator.platform` says; a test of such a key replays
 * this OS.
 */
export const HOST_OS: Os =
  process.platform === 'darwin' ? 'macos' : process.platform === 'win32' ? 'windows' : 'linux';

/** What `navigator.platform` says in the webview on each OS. */
const PLATFORMS: Readonly<Record<Os, string>> = {
  windows: 'Win32',
  macos: 'MacIntel',
  linux: 'Linux x86_64',
};

/** One file of e2e/ipc/, named `<cmd>[-<variant>].json`. */
export interface Recording extends Answer {
  /** The file name without `.json`. */
  name: string;
  cmd: string;
  args: unknown;
  /** How a variant was derived from a real answer, when it was. */
  derived?: string;
  /** The fixture project of a call on another one than `editor-codex`. */
  fixture?: string;
}

/** What `replay` is told. */
export interface ReplayOptions {
  /** The OS `app_info` answers with. */
  os: Os;
  /** The OS the browser reports (`navigator.platform`); `os` unless a test needs them to differ. */
  browser?: Os;
  /** Recordings that answer instead of others with the same cmd and args. */
  use?: readonly string[];
  /** Commands that reject, each with the error value it rejects with, instead of a recording. */
  fail?: Readonly<Record<string, unknown>>;
  /** Commands that answer with the value given, instead of a recording (plugin commands). */
  answer?: Readonly<Record<string, unknown>>;
  /** Commands whose calls no recording answers reject with `NOT_RECORDED` instead of failing the test. */
  tolerate?: readonly string[];
  /** The folder of the recordings; e2e/ipc/ unless a test of this helper names another. */
  dir?: string;
}

/** A call the page made. */
export interface Call {
  cmd: string;
  args: unknown;
}

/** The replay of one page. */
export interface Replay {
  /** Every call the page made, in order. */
  readonly calls: readonly Call[];
  /** From now on, these recordings answer instead of others with the same cmd and args. */
  use(...names: string[]): void;
  /** From now on, `cmd` answers with `value` (such as `plugin:window|is_maximized`). */
  answer(cmd: string, value: unknown): void;
  /** Sends the event `name` (such as `tauri://focus`), with `payload`, to the page's listeners. */
  emit(name: string, payload?: unknown): Promise<void>;
}

/** The window plugin's commands the title bar calls, with their default answers. */
const WINDOW_ANSWERS: Readonly<Record<string, unknown>> = {
  'plugin:window|minimize': null,
  'plugin:window|toggle_maximize': null,
  'plugin:window|close': null,
  'plugin:window|is_maximized': false,
};

/** The app's own commands answered without a recording: the native menu's model changes with the project. */
const APP_ANSWERS: Readonly<Record<string, unknown>> = {
  menu_set: null,
};

/** What a tolerated call that no recording answers rejects with. */
export const NOT_RECORDED = { kind: 'index', message: 'not recorded' } as const;

/**
 * The app reads the saved theme with `settings_theme` once at start (P14 §5.7). When a test names no
 * `settings_theme` recording and gives no answer for it, that first call gets the theme the init
 * script left in the page (`grid-noir` without one), so the theme stays. Every later call needs a
 * recording.
 */
async function themeReadAnswer(page: Page): Promise<string> {
  const left = await page.evaluate(() => (window as unknown as { __THEOS_THEME__?: string }).__THEOS_THEME__);
  return left ?? 'grid-noir';
}

const SUPPORT = fileURLToPath(new URL('.', import.meta.url));
const RECORDINGS_DIR = join(SUPPORT, '..', 'ipc');

/** Every recording in `dir` (e2e/ipc/). */
export function loadRecordings(dir: string = RECORDINGS_DIR): Recording[] {
  return readdirSync(dir)
    .filter((file) => file.endsWith('.json'))
    .map((file) => ({
      ...(JSON.parse(readFileSync(join(dir, file), 'utf8')) as Omit<Recording, 'name'>),
      name: basename(file, '.json'),
    }));
}

/** The recording that answers `call`, or why none does. */
export function choose(
  recordings: readonly Recording[],
  preferred: readonly string[],
  call: Call,
): Recording | string {
  const candidates = recordings.filter(
    (r) => r.cmd === call.cmd && isDeepStrictEqual(r.args, call.args),
  );
  const named = preferred.findLast((name) => candidates.some((r) => r.name === name));
  const plain = candidates.filter((r) => r.derived === undefined && r.fixture === undefined);
  let chosen: Recording | undefined;
  if (candidates.length === 1) {
    chosen = candidates[0];
  } else if (named !== undefined) {
    chosen = candidates.find((r) => r.name === named);
  } else if (plain.length === 1) {
    chosen = plain[0];
  }
  if (chosen !== undefined) {
    return chosen;
  }
  const shown = `${call.cmd} ${JSON.stringify(call.args)}`;
  if (candidates.length === 0) {
    return `no recording in e2e/ipc/ answers ${shown}`;
  }
  const names = candidates.map((r) => r.name).join(', ');
  return `several recordings answer ${shown} (${names}); name one in \`use\``;
}

let mockScript: Promise<string> | undefined;

/** `install-ipc-mock.ts` with Tauri's mocks, bundled by Vite into one script (once per worker). */
function installScript(): Promise<string> {
  mockScript ??= build({
    configFile: false,
    logLevel: 'silent',
    publicDir: false,
    build: {
      write: false,
      minify: false,
      lib: {
        entry: join(SUPPORT, 'install-ipc-mock.ts'),
        formats: ['iife'],
        name: 'theosReplayMock',
      },
    },
  }).then((output) => {
    const chunk = (Array.isArray(output) ? output : [output])
      .flatMap((o) => ('output' in o ? o.output : []))
      .find((o) => o.type === 'chunk');
    if (chunk === undefined) {
      throw new Error('Vite built no script from e2e/support/install-ipc-mock.ts');
    }
    return chunk.code;
  });
  return mockScript;
}

/** Answers every IPC call of `page` from the recordings; call it before `page.goto`. */
export async function replay(page: Page, options: ReplayOptions): Promise<Replay> {
  const recordings = loadRecordings(options.dir);
  const preferred = [`app_info-${options.os}`];
  const calls: Call[] = [];
  const use = (...names: string[]): void => {
    const unknown = names.filter((name) => !recordings.some((r) => r.name === name));
    if (unknown.length > 0) {
      throw new Error(`no recording named ${unknown.join(', ')} in e2e/ipc/`);
    }
    preferred.push(...names);
  };
  use(...(options.use ?? []));
  const answers: Record<string, unknown> = { ...WINDOW_ANSWERS, ...APP_ANSWERS, ...options.answer };
  /** Whether the theme read at start is still to come. */
  let themeReadPending = true;
  const answer = (cmd: string, value: unknown): void => {
    answers[cmd] = value;
  };

  await page.exposeFunction('theosReplayAnswer', async (cmd: string, args: unknown): Promise<Answer> => {
    const call = { cmd, args };
    calls.push(call);
    if (options.fail !== undefined && Object.hasOwn(options.fail, cmd)) {
      return { result: 'error', value: options.fail[cmd] };
    }
    if (Object.hasOwn(answers, cmd)) {
      return { result: 'ok', value: answers[cmd] };
    }
    if (cmd === 'settings_theme' && themeReadPending) {
      themeReadPending = false;
      if (!preferred.some((name) => name.startsWith('settings_theme'))) {
        return { result: 'ok', value: await themeReadAnswer(page) };
      }
    }
    const chosen = choose(recordings, preferred, call);
    if (typeof chosen === 'string' && options.tolerate?.includes(cmd) === true) {
      return { result: 'error', value: NOT_RECORDED };
    }
    if (typeof chosen === 'string') {
      expect.soft(chosen, 'every IPC call has a recording').toBe('');
      return { result: 'error', value: { kind: 'replay', message: chosen } };
    }
    return { result: chosen.result, value: chosen.value };
  });
  await page.addInitScript((platform) => {
    Object.defineProperty(Navigator.prototype, 'platform', { get: () => platform, configurable: true });
  }, PLATFORMS[options.browser ?? options.os]);
  await page.addInitScript({ content: await installScript() });
  const emit = (name: string, payload?: unknown): Promise<void> =>
    page.evaluate(([event, data]) => window.theosReplayEmit(event as string, data), [name, payload]);
  return { calls, use, answer, emit };
}
