// The `[[` link suggestions (spec §5.4): a state field tracks the query typed after `[[`, a view
// plugin asks Rust for the records that fit the place (`record_suggest`, 80 ms after the last
// keystroke) and shows them in the design system's popover, mounted on the body and placed under
// the query. Arrow keys move, Enter and Tab pick, Escape closes; these keys act only while the
// popover shows. Which kinds fit a place is Rust's answer; the UI only draws it. The popover
// stays out of code (Lezer's tree at the caret, display context only) and out of IME composition.
// The popover is placed in CodeMirror's measure phase (`requestMeasure`): reading the layout inside
// a plugin's `update` throws, and CodeMirror then turns the plugin off for good.

import { ensureSyntaxTree } from '@codemirror/language';
import {
  EditorSelection,
  EditorState,
  Prec,
  StateEffect,
  StateField,
  type Extension,
  type TransactionSpec,
} from '@codemirror/state';
import { EditorView, ViewPlugin, keymap, type PluginValue, type ViewUpdate } from '@codemirror/view';

import { commands, type SuggestView } from '../../../lib/ipc/bindings';
import { call } from '../../../lib/ipc/client';
import { showPopover, type PopoverHandle, type PopoverProps } from '../popover.svelte';

/** How long typing pauses before the suggestions are asked for. */
export const SUGGEST_DELAY_MS = 80;

/** The width the popover is placed for (`.tu-pop`), so it stays inside the window. */
const POPOVER_WIDTH = 380;

/** The gap between the query's line and the popover. */
const GAP = 4;

/** A `[[query` in progress. */
export interface OpenSuggest {
  /** The offset where the query starts, behind the `[[`. */
  from: number;
  /** The text typed after `[[`, up to the caret. */
  query: string;
}

/** Closes the popover (Escape, a pick, the editor losing the focus). */
export const closeSuggest = StateEffect.define<null>();

/** The nodes of Lezer's Markdown tree that are code. */
const CODE = new Set(['InlineCode', 'FencedCode', 'CodeBlock']);

/** The text between a `[[` and the caret, with no bracket, pipe, `#` or line break in it. */
const QUERY = /\[\[([^[\]|#\n]*)$/;

/** Whether `pos` lies in code according to the Markdown tree. */
function inCode(state: EditorState, pos: number): boolean {
  const tree = ensureSyntaxTree(state, pos, 20);
  for (let node = tree?.resolveInner(pos, -1) ?? null; node !== null; node = node.parent) {
    if (CODE.has(node.name)) {
      return true;
    }
  }
  return false;
}

/** The query the caret of `state` is in, or `null` outside one. */
function queryAt(state: EditorState): OpenSuggest | null {
  const { main } = state.selection;
  if (!main.empty) {
    return null;
  }
  const line = state.doc.lineAt(main.head);
  const found = QUERY.exec(state.doc.sliceString(line.from, main.head));
  if (found === null || inCode(state, main.head)) {
    return null;
  }
  const query = found[1] ?? '';
  return { from: main.head - query.length, query };
}

/** The `[[query` the caret is in; `null` when none, after Escape, or after a change that is no typing. */
export const suggestField = StateField.define<OpenSuggest | null>({
  create: () => null,
  update(value, tr) {
    if (tr.effects.some((effect) => effect.is(closeSuggest))) {
      return null;
    }
    if (tr.docChanged) {
      return tr.isUserEvent('input') || tr.isUserEvent('delete') ? queryAt(tr.state) : null;
    }
    if (value !== null && tr.selection !== undefined) {
      const now = queryAt(tr.state);
      return now !== null && now.from === value.from ? now : null;
    }
    return value;
  },
});

/** The query open in `state`, or `null`. */
export function suggestOf(state: EditorState): OpenSuggest | null {
  return state.field(suggestField, false) ?? null;
}

/** What `pickInto` needs of a view. */
interface PickHost {
  state: EditorState;
  dispatch: (spec: TransactionSpec) => void;
}

/**
 * Puts `id` in place of the query and closes the popover. The closing `]]` goes in too, unless one
 * a `|` or a `#fragment` already follows the caret. Returns false when no query is open.
 */
export function pickInto(view: PickHost, id: string): boolean {
  const open = suggestOf(view.state);
  if (open === null) {
    return false;
  }
  const head = view.state.selection.main.head;
  const { doc } = view.state;
  const next = doc.sliceString(head, head + 1);
  const closed = doc.sliceString(head, head + 2) === ']]' || next === '|' || next === '#';
  const insert = closed ? id : `${id}]]`;
  view.dispatch({
    changes: { from: open.from, to: head, insert },
    selection: EditorSelection.cursor(open.from + insert.length),
    effects: closeSuggest.of(null),
    userEvent: 'input.complete',
  });
  return true;
}

/** What the plugin shows: Rust's answer and the highlighted hit. */
interface Shown extends SuggestView {
  selected: number;
  /** The query and its start the answer is for. */
  query: string;
  from: number;
}

/** Whether the answer `shown` is for the query `open` is in now. */
export function isFresh(shown: Pick<Shown, 'query' | 'from'>, open: OpenSuggest | null): boolean {
  return open !== null && shown.query === open.query && shown.from === open.from;
}

/** Numbers the asks, so that only the newest answer counts. */
export class Latest {
  private last = 0;

  /** Starts an ask; every older ask is out of date. */
  next(): number {
    this.last += 1;
    return this.last;
  }

  /** Makes every ask so far out of date. */
  stop(): void {
    this.last += 1;
  }

  /** Whether `ask` is the newest. */
  isCurrent(ask: number): boolean {
    return ask === this.last;
  }
}

/** Where the popover goes, in viewport coordinates. */
type Place = PopoverProps['at'];

/** The plugin that asks for and draws the suggestions of the open query (exported for its tests). */
export class SuggestPlugin implements PluginValue {
  /** The answer on screen, or `null` while the popover is hidden. */
  shown: Shown | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private readonly asks = new Latest();
  private drawn: PopoverHandle | null = null;

  constructor(
    private readonly view: EditorView,
    /** The record's file, read at each ask: a moved file's tab asks about its new path. */
    private readonly file: { readonly path: string },
  ) {}

  update(update: ViewUpdate): void {
    const open = suggestOf(update.state);
    if (open === null) {
      this.stop();
      this.hide();
      return;
    }
    const before = suggestOf(update.startState);
    if (before === null || before.from !== open.from || before.query !== open.query) {
      // The answer on screen is for the old query: never shown, never picked.
      this.hide();
      this.schedule();
    } else {
      this.render();
    }
  }

  destroy(): void {
    this.stop();
    this.hide();
  }

  /** Asks for the suggestions of the open query once typing pauses. */
  schedule(): void {
    this.stop();
    this.timer = setTimeout(() => void this.run(), SUGGEST_DELAY_MS);
  }

  /** Moves the highlight by `step` hits, wrapping round. */
  move(step: number): void {
    if (this.shown === null || this.shown.hits.length === 0) {
      return;
    }
    const count = this.shown.hits.length;
    this.shown.selected = (this.shown.selected + step + count) % count;
    this.render();
  }

  /** Picks the highlighted hit; false when there is none. */
  pickSelected(): boolean {
    const shown = this.shown;
    const hit = shown?.hits[shown.selected];
    if (shown === null || hit === undefined || !isFresh(shown, suggestOf(this.view.state))) {
      return false;
    }
    return pickInto(this.view, hit.id);
  }

  /** Takes the popover down. */
  hide(): void {
    this.shown = null;
    this.drawn?.unmount();
    this.drawn = null;
  }

  private stop(): void {
    this.asks.stop();
    clearTimeout(this.timer);
    this.timer = undefined;
  }

  private async run(): Promise<void> {
    this.timer = undefined;
    const open = suggestOf(this.view.state);
    if (open === null || this.view.composing) {
      return;
    }
    const ask = this.asks.next();
    let answer: SuggestView;
    try {
      answer = await call(
        commands.recordSuggest(
          this.file.path,
          this.view.state.doc.toString(),
          this.view.state.selection.main.head,
          open.query,
        ),
      );
    } catch {
      // A failed ask keeps what is shown; the next keystroke asks again.
      return;
    }
    if (!this.asks.isCurrent(ask) || !isFresh(open, suggestOf(this.view.state))) {
      return;
    }
    this.shown = { ...answer, selected: 0, query: open.query, from: open.from };
    this.render();
  }

  /**
   * Draws `shown` under the query at the next measure, never at once: `render` runs inside
   * `update`, where CodeMirror forbids reading the layout. Takes the popover down when it cannot
   * be placed.
   */
  private render(): void {
    this.view.requestMeasure<Place | null>({
      key: this,
      read: () => this.place(),
      write: (at) => this.draw(at),
    });
  }

  /** Where the popover goes under the query, or `null` when it cannot be placed (measure phase). */
  private place(): Place | null {
    const open = suggestOf(this.view.state);
    if (open === null || this.shown === null || !this.view.dom.isConnected || !this.view.hasFocus) {
      return null;
    }
    const coords = this.view.coordsAtPos(open.from);
    if (coords === null) {
      return null;
    }
    return {
      left: Math.max(0, Math.min(coords.left, window.innerWidth - POPOVER_WIDTH - GAP)),
      top: coords.bottom + GAP,
    };
  }

  /** Shows `shown` at `at`, or takes the popover down (write phase). */
  private draw(at: Place | null): void {
    const shown = this.shown;
    if (shown === null || at === null) {
      this.drawn?.unmount();
      this.drawn = null;
      return;
    }
    const props: PopoverProps = {
      slot: shown.slot,
      kinds: shown.kinds,
      hits: shown.hits,
      selected: shown.selected,
      at,
      query: shown.query,
      onpick: (id: string) => {
        pickInto(this.view, id);
        this.view.focus();
      },
    };
    if (this.drawn === null) {
      this.drawn = showPopover(props);
    } else {
      this.drawn.set(props);
    }
  }
}

/**
 * The link suggestions of the editor of the record file `session.path` (read at each ask, so it
 * follows a moved file, as the drafts do): the query field, the
 * plugin that asks Rust and draws the popover, and the popover's keys at high precedence (each
 * returns false while no popover shows, so the editor's keys keep their meaning).
 */
export function linkSuggest(session: { path: string }): Extension {
  const plugin = ViewPlugin.fromClass(
    class extends SuggestPlugin {
      constructor(view: EditorView) {
        super(view, session);
      }
    },
    {
      eventHandlers: {
        compositionend(this: SuggestPlugin) {
          this.schedule();
        },
        blur(this: SuggestPlugin, _event, view) {
          if (suggestOf(view.state) !== null) {
            view.dispatch({ effects: closeSuggest.of(null) });
          }
        },
      },
    },
  );
  /** A key that acts on the popover while it shows hits, else is left to the editor. */
  const onPopover =
    (act: (value: SuggestPlugin) => boolean) =>
    (view: EditorView): boolean => {
      const value = view.plugin(plugin);
      return value !== null && value.shown !== null && value.shown.hits.length > 0 ? act(value) : false;
    };
  return Prec.high([
    suggestField,
    plugin,
    keymap.of([
      {
        key: 'ArrowDown',
        run: onPopover((value) => {
          value.move(1);
          return true;
        }),
      },
      {
        key: 'ArrowUp',
        run: onPopover((value) => {
          value.move(-1);
          return true;
        }),
      },
      { key: 'Enter', run: onPopover((value) => value.pickSelected()) },
      { key: 'Tab', run: onPopover((value) => value.pickSelected()) },
      {
        key: 'Escape',
        run: (view) => {
          if (suggestOf(view.state) === null) {
            return false;
          }
          view.dispatch({ effects: closeSuggest.of(null) });
          return true;
        },
      },
    ]),
  ]);
}
