import { render } from 'svelte/server';
import { afterEach, expect, test, vi } from 'vitest';

import Stage from '../../components/Stage.svelte';
import { applyTheme, listenForSettings, rereadTheme, themeOf } from './theme.svelte';

const mocks = vi.hoisted(() => ({
  settingsView: vi.fn(),
  handlers: [] as Array<(view: unknown) => void>,
}));

vi.mock('../ipc/bindings', () => ({ commands: { settingsView: mocks.settingsView } }));
vi.mock('../ipc/settings-events', () => ({
  onSettingsChanged: (handler: (view: unknown) => void) => {
    mocks.handlers.push(handler);
    return Promise.resolve(() => undefined);
  },
}));

/** A settings view whose theme is `value`. */
const viewOf = (value: string): unknown => ({
  pages: [{ id: 'appearance', rows: [{ kind: 'setting', key: 'appearance.theme', value }] }],
});

type Listener = (event: { matches: boolean }) => void;

/** A media query the test can flip. */
function fakeQuery(initial: boolean) {
  const listeners = new Set<Listener>();
  const query = {
    matches: initial,
    addEventListener: (_: string, fn: Listener) => listeners.add(fn),
    removeEventListener: (_: string, fn: Listener) => listeners.delete(fn),
  };
  return {
    query,
    listeners,
    flip(matches: boolean) {
      query.matches = matches;
      listeners.forEach((fn) => fn({ matches }));
    },
  };
}

/** A root that remembers its `data-theme`. */
function fakeRoot() {
  const root = {
    theme: '',
    setAttribute(name: string, value: string) {
      if (name === 'data-theme') {
        root.theme = value;
      }
    },
  };
  return root;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

// AC: CE-39.5
test('system_follows_the_media_query', () => {
  const media = fakeQuery(true);
  vi.stubGlobal('matchMedia', () => media.query);
  const root = fakeRoot();
  applyTheme('system', root);
  expect(root.theme).toBe('grid-light');
  media.flip(false);
  expect(root.theme).toBe('grid-noir');
  media.flip(true);
  expect(root.theme).toBe('grid-light');
});

// AC: CE-39.5
test('explicit_choice_ignores_the_media_query', () => {
  const media = fakeQuery(true);
  vi.stubGlobal('matchMedia', () => media.query);
  const root = fakeRoot();
  applyTheme('system', root);
  expect(media.listeners.size).toBe(1);
  applyTheme('grid-noir', root);
  expect(media.listeners.size).toBe(0);
  media.flip(true);
  expect(root.theme).toBe('grid-noir');
  applyTheme('system', root);
  applyTheme('system', root);
  expect(media.listeners.size).toBe(1);
});

// AC: CE-39.5
test('the_theme_is_read_from_the_appearance_row_of_a_view', () => {
  const view = {
    pages: [{ id: 'appearance', rows: [{ kind: 'setting', key: 'appearance.theme', value: 'system' }] }],
  };
  expect(themeOf(view as never)).toBe('system');
  expect(themeOf({ pages: [] } as never)).toBeNull();
});

// AC: CE-39.5
test('the_stage_is_marked_grid_noir', () => {
  const { body } = render(Stage, { props: { children: (() => {}) as never } });
  expect(body).toContain('class="stage"');
  expect(body).toContain('data-theme="grid-noir"');
});

// AC: CE-39.5
test('a_stale_theme_read_does_not_override_an_event', async () => {
  const root = fakeRoot();
  vi.stubGlobal('document', { documentElement: root });
  let answer: (value: unknown) => void = () => undefined;
  mocks.settingsView.mockReturnValue(new Promise((resolve) => (answer = resolve)));
  const stop = listenForSettings();
  const read = rereadTheme();
  // An event arrives while the read is on its way; the read answers with the older choice after it.
  mocks.handlers.at(-1)?.(viewOf('grid-light'));
  expect(root.theme).toBe('grid-light');
  answer({ status: 'ok', data: viewOf('grid-noir') });
  await read;
  expect(root.theme).toBe('grid-light');
  stop();
});

// AC: CE-39.5
test('a_theme_read_without_an_event_is_applied', async () => {
  const root = fakeRoot();
  vi.stubGlobal('document', { documentElement: root });
  mocks.settingsView.mockResolvedValue({ status: 'ok', data: viewOf('grid-light') });
  await rereadTheme();
  expect(root.theme).toBe('grid-light');
});
