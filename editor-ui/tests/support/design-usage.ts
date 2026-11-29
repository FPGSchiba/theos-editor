// What the design system defines, and what the UI uses of it (P51 §5.7, CE-84.5). Real parsers
// read everything: Svelte's compiler parses a `.svelte` file (markup, script and `<style>`) and
// also the plain CSS files of `design/theos-ui/` (wrapped in a `<style>` block, so Svelte's own CSS
// parser reads them); TypeScript's compiler API reads the `.ts` files' string literals. No new
// dependency: both are already devDependencies.

import ts from 'typescript';
import { parse } from 'svelte/compiler';

/** A node of a Svelte, ESTree or CSS tree: every node has a `type`, the rest is walked blindly. */
type Node = { type?: string; [key: string]: unknown };

/** What one source file uses of the design system. */
export interface Usage {
  /** `tu-*` class names written whole. */
  classes: Set<string>;
  /** `tu-*` fragments that end in `-`: the start of a name built at run time. */
  prefixes: Set<string>;
  /** Custom properties read with `var(--…)`. */
  reads: Set<string>;
  /** Custom properties the file sets, with the value when it is known text (`null` when computed). */
  sets: Map<string, string | null>;
}

/** What `design/theos-ui/` defines. */
export interface Definitions {
  classes: Set<string>;
  properties: Set<string>;
}

const CLASS_TOKEN = /(?<![\w-])tu-[\w-]+/g;
const VAR_READ = /var\(\s*(--[\w-]+)/g;
const STYLE_SET = /(--[\w-]+)\s*:\s*([^;]+)/g;

const empty = (): Usage => ({
  classes: new Set(),
  prefixes: new Set(),
  reads: new Set(),
  sets: new Map(),
});

/** Takes the class names and `var(--…)` reads of one string the author wrote. */
function takeText(text: string, usage: Usage): void {
  for (const [token] of text.matchAll(CLASS_TOKEN)) {
    (token.endsWith('-') ? usage.prefixes : usage.classes).add(token);
  }
  for (const [, name] of text.matchAll(VAR_READ)) {
    if (name !== undefined) {
      usage.reads.add(name);
    }
  }
}

/** Walks a Svelte, ESTree or CSS tree, taking what each string-like node holds. */
function walk(node: unknown, usage: Usage, attribute: string | null): void {
  if (Array.isArray(node)) {
    for (const child of node) {
      walk(child, usage, attribute);
    }
    return;
  }
  if (typeof node !== 'object' || node === null) {
    return;
  }
  const n = node as Node;
  const inside = n.type === 'Attribute' ? String(n['name']) : attribute;
  switch (n.type) {
    case 'Text':
      // Text is a design use only in a `class` or `style` attribute; elsewhere it is prose or data.
      if ((attribute === 'class' || attribute === 'style') && typeof n['data'] === 'string') {
        takeText(n['data'], usage);
        for (const [, name, value] of n['data'].matchAll(STYLE_SET)) {
          if (name !== undefined) {
            usage.sets.set(name, value?.trim() ?? null);
          }
        }
      }
      return;
    case 'Literal':
      if (typeof n['value'] === 'string') {
        takeText(n['value'], usage);
      }
      return;
    case 'TemplateElement': {
      const cooked = (n['value'] as { cooked?: string | null } | undefined)?.cooked;
      if (typeof cooked === 'string') {
        takeText(cooked, usage);
      }
      return;
    }
    case 'ClassDirective':
      takeText(String(n['name']), usage);
      break;
    case 'StyleDirective': {
      const name = String(n['name']);
      if (name.startsWith('--')) {
        const value = n['value'];
        usage.sets.set(name, value === true || Array.isArray(value) ? textOf(value) : null);
      }
      break;
    }
    case 'Declaration': {
      const property = String(n['property']);
      const value = String(n['value']);
      takeText(value, usage);
      if (property.startsWith('--')) {
        usage.sets.set(property, value.trim());
      }
      return;
    }
    case 'ClassSelector':
      // A component's own rule that names a design class (`button.tu-rail__item`) uses it.
      takeText(`.${String(n['name'])}`, usage);
      return;
    default:
  }
  for (const [key, child] of Object.entries(n)) {
    if (key !== 'loc' && key !== 'name_loc') {
      walk(child, usage, inside);
    }
  }
}

/** The text of an attribute value made of `Text` nodes only, else `null`. */
function textOf(value: unknown): string | null {
  if (!Array.isArray(value) || !value.every((part: Node) => part.type === 'Text')) {
    return null;
  }
  return value.map((part: Node) => String(part['data'])).join('');
}

/** What the `.svelte` file `source` uses: its markup, its scripts and its `<style>` block. */
export function svelteUsage(source: string): Usage {
  const usage = empty();
  walk(parse(source, { modern: true }), usage, null);
  return usage;
}

/** What the `.ts` file `source` uses: the string literals and template parts it holds. */
export function typescriptUsage(source: string): Usage {
  const usage = empty();
  const visit = (node: ts.Node): void => {
    if (ts.isStringLiteralLike(node)) {
      takeText(node.text, usage);
    } else if (ts.isTemplateHead(node) || ts.isTemplateMiddle(node) || ts.isTemplateTail(node)) {
      takeText(node.text, usage);
    }
    ts.forEachChild(node, visit);
  };
  visit(ts.createSourceFile('usage.ts', source, ts.ScriptTarget.Latest, true));
  return usage;
}

/** What a plain CSS file defines: every class of a selector and every custom property it sets. */
export function cssDefinitions(css: string): Definitions {
  const definitions: Definitions = { classes: new Set(), properties: new Set() };
  const collect = (node: unknown): void => {
    if (Array.isArray(node)) {
      node.forEach(collect);
    } else if (typeof node === 'object' && node !== null) {
      const n = node as Node;
      if (n.type === 'ClassSelector') {
        definitions.classes.add(String(n['name']));
      } else if (n.type === 'Declaration' && String(n['property']).startsWith('--')) {
        definitions.properties.add(String(n['property']));
      }
      for (const [key, child] of Object.entries(n)) {
        if (key !== 'loc') {
          collect(child);
        }
      }
    }
  };
  // Svelte reads CSS only inside a component's `<style>`; the CSS files carry none of their own.
  collect(parse(`<style>${css}</style>`, { modern: true }).css);
  return definitions;
}

/** The sum of two definitions. */
export function merge(a: Definitions, b: Definitions): Definitions {
  return {
    classes: new Set([...a.classes, ...b.classes]),
    properties: new Set([...a.properties, ...b.properties]),
  };
}
