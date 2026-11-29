<!-- The About popover (`tu-pop`, Instrument; P51 §5.4): the version and the licence, read-only.
     Like the palette it is modal: Esc or a click outside closes it and gives the focus back, and
     Tab stays in it. -->
<script lang="ts">
  import { app } from '../lib/state/app.svelte';
  import { closeAbout } from '../lib/state/about.svelte';

  let dialog: HTMLElement | undefined = $state();

  $effect(() => {
    dialog?.focus();
  });

  /** Esc closes the popover; Tab keeps the focus on it, which has nothing else to reach. */
  function onkeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      void closeAbout();
    } else if (event.key !== 'Tab') {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
  }
</script>

<div class="scrim" role="presentation" onclick={() => void closeAbout()}></div>
<div
  bind:this={dialog}
  class="tu-pop tu-instrument about"
  role="dialog"
  aria-modal="true"
  aria-label="About Theos Editor"
  tabindex="-1"
  {onkeydown}
>
  <div class="tu-pop__head">About Theos Editor</div>
  <div class="tu-pop__row row">
    <span class="tu-pop__kind">version</span><span class="tu-pop__title">{app.version}</span>
  </div>
  <div class="tu-pop__row row">
    <span class="tu-pop__kind">licence</span><span class="tu-pop__title">{app.license}</span>
  </div>
  <div class="tu-pop__foot"><span>esc close</span></div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 10;
  }

  .about {
    position: fixed;
    top: var(--sp-48);
    left: 50%;
    transform: translateX(-50%);
    z-index: 11;
  }

  .about:focus {
    outline: none;
  }

  .row {
    grid-template-columns: 64px minmax(0, 1fr);
    cursor: default;
  }
</style>
