// The build uses only what the design system describes (P51 §5.7, CE-84.5): every `tu-*` class and
// every `var(--…)` in `editor-ui/src` is defined in `design/theos-ui/tokens.css` or
// `components/bundle.css`. The parsers are Svelte's compiler (components and CSS) and TypeScript's
// (modules); see support/design-usage.ts.

import { globSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test } from 'vitest';

import {
  cssDefinitions,
  merge,
  svelteUsage,
  typescriptUsage,
  type Definitions,
  type Usage,
} from './support/design-usage';

const PACKAGE = fileURLToPath(new URL('..', import.meta.url));
const DESIGN = join(PACKAGE, '..', 'design', 'theos-ui');

/** Custom properties the design reads but the build sets inline, per ruling 3 of P51. */
const SET_BY_THE_BUILD = new Set(['--sub-top', '--sub-shift']);

const read = (path: string): string => readFileSync(path, 'utf8');

const definitions: Definitions = merge(
  cssDefinitions(read(join(DESIGN, 'tokens.css'))),
  cssDefinitions(read(join(DESIGN, 'components', 'bundle.css'))),
);

const svelteFiles = globSync('src/**/*.svelte', { cwd: PACKAGE });
const typescriptFiles = globSync('src/**/*.ts', { cwd: PACKAGE }).filter(
  (file) => !file.endsWith('.test.ts'),
);

/** The usage of every source file, by file. */
const usages = new Map<string, Usage>([
  ...svelteFiles.map((file): [string, Usage] => [file, svelteUsage(read(join(PACKAGE, file)))]),
  ...typescriptFiles.map((file): [string, Usage] => [file, typescriptUsage(read(join(PACKAGE, file)))]),
]);

/** Every custom property a source file sets, by name, with its values. */
function localProperties(): Map<string, { file: string; value: string | null }[]> {
  const local = new Map<string, { file: string; value: string | null }[]>();
  for (const [file, usage] of usages) {
    for (const [name, value] of usage.sets) {
      local.set(name, [...(local.get(name) ?? []), { file, value }]);
    }
  }
  return local;
}

test('the test reads the design system and the sources', () => {
  expect(definitions.classes.has('tu-window')).toBe(true);
  expect(definitions.properties.has('--text')).toBe(true);
  expect(svelteFiles.length).toBeGreaterThan(0);
  expect(typescriptFiles.length).toBeGreaterThan(0);
});

// AC: CE-84.5
test('every tu-* class the UI uses is defined by the design system', () => {
  const unknown = [...usages].flatMap(([file, usage]) =>
    [...usage.classes].filter((name) => !definitions.classes.has(name)).map((name) => `${file}: ${name}`),
  );
  expect(unknown).toEqual([]);
});

// AC: CE-84.5
test('a class name built at run time starts like a class of the design system', () => {
  const unknown = [...usages].flatMap(([file, usage]) =>
    [...usage.prefixes]
      .filter((prefix) => ![...definitions.classes].some((name) => name.startsWith(prefix)))
      .map((prefix) => `${file}: ${prefix}…`),
  );
  expect(unknown).toEqual([]);
});

// AC: CE-84.5
test('every var(--…) the UI reads is defined by the design system or set from tokens', () => {
  const local = localProperties();
  const unknown = [...usages].flatMap(([file, usage]) =>
    [...usage.reads]
      .filter(
        (name) =>
          !definitions.properties.has(name) && !SET_BY_THE_BUILD.has(name) && !local.has(name),
      )
      .map((name) => `${file}: var(${name})`),
  );
  expect(unknown).toEqual([]);
});

// A property the design defines (`--depth` of a tree row) is a parameter the UI may set to a value.
// AC: CE-84.5
test('a custom property the UI invents is an alias of a design token', () => {
  const ALIAS = /^var\(\s*(--[\w-]+)\s*\)$/;
  const local = localProperties();
  const breaches = [...local].flatMap(([name, sets]) =>
    SET_BY_THE_BUILD.has(name) || definitions.properties.has(name)
      ? []
      : sets.flatMap(({ file, value }) => {
          const target = value === null ? undefined : ALIAS.exec(value)?.[1];
          return target !== undefined && (definitions.properties.has(target) || local.has(target))
            ? []
            : [`${file}: ${name}: ${value ?? '(computed)'} is not var(--design-token)`];
        }),
  );
  expect(breaches).toEqual([]);
});

// AC: CE-84.5
test('the parsers see classes, directives, expressions and style blocks', () => {
  const usage = svelteUsage(`<script lang="ts">
  const dynamic = \`tu-run--\${kind}\`;
</script>
<p title="tu-not-a-use" class="tu-a b {on ? 'tu-c' : ''}" class:tu-d={on} style="color: var(--text); --q: var(--red)"
  style:--sub-top="1px">x tu-prose-not-a-class</p>
<style>
  button.tu-e { color: var(--panel); --own: var(--text); }
  @media (min-width: 1px) { .tu-f { margin: 0 } }
</style>`);
  expect([...usage.classes].sort()).toEqual(['tu-a', 'tu-c', 'tu-d', 'tu-e', 'tu-f']);
  expect([...usage.prefixes]).toEqual(['tu-run--']);
  expect([...usage.reads].sort()).toEqual(['--red', '--text', '--panel'].sort());
  expect(Object.fromEntries(usage.sets)).toEqual({
    '--q': 'var(--red)',
    '--sub-top': '1px',
    '--own': 'var(--text)',
  });
  expect(typescriptUsage("const a = 'tu-g'; const b = `tu-h--${x}`;").classes.has('tu-g')).toBe(true);
  expect(cssDefinitions('.tu-x:hover .tu-y { --z: 1px } @media (min-width:1px) { .tu-w {} }')).toEqual({
    classes: new Set(['tu-x', 'tu-y', 'tu-w']),
    properties: new Set(['--z']),
  });
});
