<!-- The window controls of the frameless window (P51 §5.3): minimize, maximize or restore, close.
     The maximize button carries the id the Windows snap-layout plugin looks for. -->
<script lang="ts">
  import { onMount } from 'svelte';

  import { close, MAXIMIZE_BUTTON_ID, minimize, onSnapHover, toggleMaximize } from '../lib/ipc/window';

  interface Props {
    /** Whether the window is maximized (the middle button then restores). */
    maximized: boolean;
  }

  let { maximized }: Props = $props();
  /** The pointer is over the maximize button or its snap overlay. */
  let hovered = $state(false);

  onMount(() => {
    let unlisten: (() => void) | undefined;
    let gone = false;
    onSnapHover((over) => (hovered = over)).then(
      (off) => (gone ? off() : (unlisten = off)),
      () => undefined,
    );
    return () => {
      gone = true;
      unlisten?.();
    };
  });
</script>

<div class="tu-winctl" role="group" aria-label="Window">
  <button class="tu-winctl__btn" type="button" aria-label="Minimize" onclick={() => void minimize()}
    >−</button
  >
  <button
    id={MAXIMIZE_BUTTON_ID}
    class="tu-winctl__btn"
    class:is-hovered={hovered}
    type="button"
    aria-label={maximized ? 'Restore' : 'Maximize'}
    onclick={() => void toggleMaximize()}
    onpointerenter={() => (hovered = true)}
    onpointerleave={() => (hovered = false)}>{maximized ? '▫' : '□'}</button
  >
  <button class="tu-winctl__btn is-close" type="button" aria-label="Close" onclick={() => void close()}
    >✕</button
  >
</div>
