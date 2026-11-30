<!-- The editor of a record tab (spec §5.2): mounts the tab's CodeMirror view, which outlives this
     component, so text, selection and history stay while the tab or the mode changes, and gives it
     the app's keys for the app's OS and the handover of undo and redo input events. -->
<script lang="ts">
  import type { EditorView } from '@codemirror/view';

  import { app } from '../../../lib/state/app.svelte';
  import { appKeys } from './appkeys';
  import { historyInput, runFromEditor } from './run';
  import { keysSlot } from './setup';
  import { closeSuggest } from './suggest';

  interface Props {
    /** The tab's view, from its session. */
    view: EditorView;
  }

  let { view }: Props = $props();

  $effect(() => {
    view.dispatch({
      effects: keysSlot.reconfigure([appKeys(app.os, runFromEditor), historyInput]),
    });
  });

  /** Puts the view into `host` while this component shows it; the view itself lives on. */
  function mount(host: HTMLElement): () => void {
    host.append(view.dom);
    view.requestMeasure();
    view.focus();
    return () => {
      // The view outlives its tab's window: a popover must not outlive the window.
      view.dispatch({ effects: closeSuggest.of(null) });
      view.dom.remove();
    };
  }
</script>

<div class="editor" {@attach mount}></div>

<style>
  .editor {
    min-height: var(--sp-48);
  }
</style>
