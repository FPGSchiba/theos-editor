<!-- The compare view (P12 §5.9): `@codemirror/merge`'s MergeView with my text on the left
     (editable) and the disk's on the right (read-only), the changed chunks marked and a "take this
     chunk" control on each. Done gives back the left side; Cancel gives back nothing. It takes three
     texts and gives one back, so other conflicts (P13's pull, CE-36.3) can use it. The front matter
     shows raw on both sides. -->
<script lang="ts">
  import { history, historyKeymap } from '@codemirror/commands';
  import { MergeView } from '@codemirror/merge';
  import { EditorState } from '@codemirror/state';
  import { EditorView, keymap } from '@codemirror/view';

  import Button from '../../components/Button.svelte';
  import { theme } from './editor/theme';

  interface Props {
    /** My text. */
    mine: string;
    /** The other text (the disk's), shown read-only. */
    theirs: string;
    /** The left side's starting text when it is not `mine` (a merge with its conflicts). */
    seed?: string;
    /** Called with the left side's text on Done. */
    ondone: (text: string) => void;
    /** Called on Cancel. */
    oncancel: () => void;
  }

  let { mine, theirs, seed, ondone, oncancel }: Props = $props();

  let merge: MergeView | null = null;

  /** Builds the merge view in `host` with the texts it opened with; it goes when the view does. */
  function mount(host: HTMLElement): () => void {
    const view = new MergeView({
      // The left side keeps its own history, so edits and taken chunks can be undone in the view.
      a: { doc: seed ?? mine, extensions: [theme, history(), keymap.of(historyKeymap)] },
      b: {
        doc: theirs,
        extensions: [theme, EditorState.readOnly.of(true), EditorView.editable.of(false)],
      },
      parent: host,
      revertControls: 'b-to-a',
      highlightChanges: true,
      gutter: true,
    });
    merge = view;
    view.a.focus();
    return () => {
      view.destroy();
      merge = null;
    };
  }

  function done(): void {
    if (merge !== null) {
      ondone(merge.a.state.doc.toString());
    }
  }
</script>

<div class="merge-compare tu-instrument">
  <div class="head">
    <span class="side">Your text</span>
    <span class="side">On disk</span>
  </div>
  <div class="views" {@attach mount}></div>
  <div class="foot">
    <Button variant="accent" onclick={done}>Done</Button>
    <Button onclick={oncancel}>Cancel</Button>
  </div>
</div>

<style>
  .merge-compare {
    display: flex;
    flex-direction: column;
    gap: var(--sp-8);
    padding: var(--sp-12) var(--sp-24) var(--sp-32);
  }

  .head {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-16);
    color: var(--textDim);
  }

  .views {
    border: 1px solid var(--border);
  }

  .foot {
    display: flex;
    gap: var(--sp-8);
    justify-content: flex-end;
  }
</style>
