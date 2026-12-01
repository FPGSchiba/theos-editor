// Write mode's Markdown look (spec §5.3, ported from P10's live preview): Lezer's display marks
// (`HeaderMark`, `EmphasisMark`, `CodeMark`, `QuoteMark`, `LinkMark`, `URL`) and thematic breaks
// are hidden on every line no selection touches and show raw on the lines one does, so a delete
// never takes a mark the author did not see. Headings, emphasis, inline code, Markdown links, block
// quotes, lists, code blocks and tables get line and mark classes in the manuscript register of
// P11's Read mode. Lezer is used for display only (Rust owns the meaning): a wikilink's text is
// left to the link chips, and the front matter to its widget.

import { syntaxTree } from '@codemirror/language';
import type { EditorState, Extension, Range } from '@codemirror/state';
import {
  Decoration,
  EditorView,
  ViewPlugin,
  type DecorationSet,
  type ViewUpdate,
} from '@codemirror/view';

import { calloutsOf, hasHeadWidget } from './callouts';
import { draftField } from './context';
import { frontOf } from './front';

const HEADING = /^(?:ATXHeading|SetextHeading)([1-6])$/;
const hidden = Decoration.replace({});
/** Heading lines take the design system's manuscript type (`tokens.css`). */
const headingLines = ['ms-title', 'ms-h2', 'ms-h3', 'ms-h3', 'ms-h3', 'ms-h3'].map((size) =>
  Decoration.line({ class: `cm-theos-heading ${size}` }),
);
const quoteLine = Decoration.line({ class: 'cm-theos-quote' });
const listLine = Decoration.line({ class: 'cm-theos-list' });
const codeLine = Decoration.line({ class: 'cm-theos-codeblock ms-mono', attributes: { spellcheck: 'false' } });
const tableLine = Decoration.line({ class: 'cm-theos-table ms-mono' });
const ruleLine = Decoration.line({ class: 'cm-theos-rule' });
const emphasis = Decoration.mark({ class: 'cm-theos-em' });
const strong = Decoration.mark({ class: 'cm-theos-strong' });
const code = Decoration.mark({ class: 'cm-theos-code ms-mono', attributes: { spellcheck: 'false' } });
const link = Decoration.mark({ class: 'cm-theos-mdlink' });
const dim = Decoration.mark({ class: 'cm-theos-mark' });

/** The marks hidden off the caret, by node name, when `hide` says so for the node's parent. */
const HIDDEN: Record<string, (parent: string | undefined) => boolean> = {
  EmphasisMark: () => true,
  HeaderMark: (parent) => parent?.startsWith('ATXHeading') === true,
  CodeMark: (parent) => parent === 'InlineCode',
  QuoteMark: () => true,
  LinkMark: (parent) => parent === 'Link' || parent === 'Autolink',
  URL: (parent) => parent === 'Link',
};

/** The marks after which one space hides with them (`## `, `> `). */
const SPACED = new Set(['HeaderMark', 'QuoteMark']);

/** Lines whose block gets a line class, by node name. */
const BLOCK_LINES: Record<string, Decoration> = {
  Blockquote: quoteLine,
  ListItem: listLine,
  FencedCode: codeLine,
  CodeBlock: codeLine,
  Table: tableLine,
};

/** The spans whose nodes the marks leave alone: the front matter and the draft's wikilinks. */
function leftAlone(state: EditorState): Array<{ from: number; to: number }> {
  const spans = (state.field(draftField, false)?.links ?? []).map((l) => l.range);
  const front = frontOf(state);
  return front === null ? spans : [front, ...spans];
}

/** Whether a selection touches a line of `from`..`to` (P10's raw lines). */
function touchedLines(state: EditorState): (from: number, to: number) => boolean {
  const { doc } = state;
  const raw = state.selection.ranges.map((r) => [doc.lineAt(r.from).from, doc.lineAt(r.to).to] as const);
  return (from, to) => raw.some(([start, end]) => start <= to && end >= from);
}

/** The decorations of the visible part of `view`. */
function build(view: EditorView): DecorationSet {
  const { state } = view;
  const { doc } = state;
  const isRaw = touchedLines(state);
  const skip = leftAlone(state);
  const inSkipped = (from: number, to: number): boolean =>
    skip.some((s) => s.from <= from && to <= s.to);
  const found: Array<Range<Decoration>> = [];
  const eachLine = (from: number, to: number, line: Decoration): void => {
    for (let at = doc.lineAt(from).number; at <= doc.lineAt(to).number; at += 1) {
      found.push(line.range(doc.line(at).from));
    }
  };
  // A callout's lines take the callout's look (`callouts.ts`), and a head drawn as a widget keeps
  // its `> ` under the widget.
  const callouts = calloutsOf(state);
  const calloutAt = (from: number): boolean => callouts.some((c) => c.range.from === from);
  const heads = callouts.filter(hasHeadWidget).map((c) => c.head);
  const inHead = (pos: number): boolean => heads.some((h) => h.from <= pos && pos < h.to);
  const tree = syntaxTree(state);
  for (const { from, to } of view.visibleRanges) {
    tree.iterate({
      from,
      to,
      enter(node) {
        const { name } = node;
        if (inSkipped(node.from, node.to)) {
          return false;
        }
        const heading = HEADING.exec(name);
        const block = BLOCK_LINES[name];
        if (heading !== null) {
          const size = headingLines[Number(heading[1]) - 1];
          if (size !== undefined) {
            found.push(size.range(doc.lineAt(node.from).from));
          }
        } else if (block !== undefined && !(name === 'Blockquote' && calloutAt(node.from))) {
          eachLine(node.from, node.to, block);
        } else if (name === 'HorizontalRule') {
          found.push(ruleLine.range(doc.lineAt(node.from).from));
          if (!isRaw(node.from, node.to)) {
            found.push(hidden.range(node.from, node.to));
          }
        } else if (name === 'Emphasis') {
          found.push(emphasis.range(node.from, node.to));
        } else if (name === 'StrongEmphasis') {
          found.push(strong.range(node.from, node.to));
        } else if (name === 'InlineCode') {
          found.push(code.range(node.from, node.to));
        } else if (name === 'Link' && node.node.getChild('URL') !== null) {
          found.push(link.range(node.from, node.to));
        } else if (name === 'Link') {
          // A bracket that is no Markdown link (a wikilink's inner `[id]`) stays as it is.
          return false;
        } else if (name === 'ListMark' || name === 'CodeInfo' || name === 'TableDelimiter') {
          found.push(dim.range(node.from, node.to));
        } else if (name === 'CodeMark' && node.node.parent?.name !== 'InlineCode') {
          found.push(dim.range(node.from, node.to));
        }
        const hide = HIDDEN[name];
        if (
          hide !== undefined &&
          hide(node.node.parent?.name) &&
          !isRaw(node.from, node.to) &&
          !inHead(node.from)
        ) {
          const space = SPACED.has(name) && doc.sliceString(node.to, node.to + 1) === ' ' ? 1 : 0;
          found.push(hidden.range(node.from, node.to + space));
        }
        return undefined;
      },
    });
  }
  return Decoration.set(found, true);
}

/** The view plugin that keeps the marks of the visible lines. */
const marks = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;

    constructor(view: EditorView) {
      this.decorations = build(view);
    }

    update(update: ViewUpdate): void {
      if (
        update.docChanged ||
        update.selectionSet ||
        update.viewportChanged ||
        syntaxTree(update.startState) !== syntaxTree(update.state) ||
        update.startState.field(draftField, false) !== update.state.field(draftField, false)
      ) {
        this.decorations = build(update.view);
      }
    }
  },
  { decorations: (plugin) => plugin.decorations },
);

/** The look of the marks, from the design tokens only. */
const look = EditorView.baseTheme({
  '.cm-theos-heading': { color: 'var(--text)' },
  '.cm-theos-em': { fontStyle: 'italic' },
  '.cm-theos-strong': { color: 'var(--text)', fontWeight: '600' },
  '.cm-theos-code': {
    padding: '1px var(--sp-4)',
    background: 'var(--panel2)',
    borderRadius: 'var(--radius-instrument)',
    color: 'var(--text)',
  },
  '.cm-theos-mdlink': { color: 'var(--text)', textDecoration: 'underline' },
  '.cm-theos-mark': { color: 'var(--textDim)' },
  '.cm-theos-quote': { paddingLeft: 'var(--sp-12)', borderLeft: '1px solid var(--borderHi)' },
  '.cm-theos-list': { paddingLeft: 'var(--sp-4)' },
  '.cm-theos-codeblock, .cm-theos-table': { background: 'var(--panel2)', color: 'var(--text)' },
  '.cm-theos-rule': { borderTop: '1px solid var(--border)' },
});

/** Write mode's Markdown marks: hidden off the caret, raw on the lines a selection touches. */
export function markdownMarks(): Extension {
  return [marks, look];
}
