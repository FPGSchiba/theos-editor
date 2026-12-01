<!-- The app's own dialog (`tu-pop`, Instrument; P12 §5.7): a question and its answers, such as
     "Save F-04 before closing?" with Save, Don't save and Cancel. It is modal: the shell's keys do
     not run while it is open, Tab stays among its buttons, and Esc or a click outside chooses the
     last answer (Cancel). -->
<script lang="ts">
  import { answer, dialog, dismiss } from '../lib/state/dialog.svelte';

  let box: HTMLElement | undefined = $state();

  /** The buttons of the open dialog, in order. */
  function buttons(): HTMLButtonElement[] {
    return box === undefined ? [] : [...box.querySelectorAll('button')];
  }

  // The first answer has the focus when the dialog opens.
  $effect(() => {
    if (dialog.question !== null) {
      buttons()[0]?.focus();
    }
  });

  /**
   * Esc chooses the last answer, Tab and Shift+Tab move among the buttons, and no key reaches the
   * shell's listener, so no command runs behind the dialog. Enter and Space press the button.
   */
  function onkeydown(event: KeyboardEvent): void {
    event.stopPropagation();
    if (event.key === 'Escape') {
      event.preventDefault();
      dismiss();
      return;
    }
    if (event.key === 'Tab') {
      event.preventDefault();
      const all = buttons();
      const at = all.findIndex((button) => button === document.activeElement);
      const next = (at + (event.shiftKey ? -1 : 1) + all.length) % all.length;
      all[next]?.focus();
      return;
    }
    if (event.ctrlKey || event.metaKey || event.altKey) {
      event.preventDefault();
    }
  }
</script>

{#if dialog.question !== null}
  <div class="scrim" role="presentation" onclick={dismiss}></div>
  <div
    bind:this={box}
    class="tu-pop tu-instrument dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="app-dialog-title"
    aria-describedby="app-dialog-text"
    tabindex="-1"
    {onkeydown}
  >
    <div class="tu-pop__head" id="app-dialog-title">{dialog.question.title}</div>
    <p class="text" id="app-dialog-text">{dialog.question.text}</p>
    <div class="tu-pop__foot answers">
      {#each dialog.question.choices as choice, index (choice)}
        <button
          class="tu-btn"
          class:tu-btn--accent={index === 0}
          class:tu-btn--secondary={index !== 0}
          type="button"
          onclick={() => void answer(choice)}>{choice}</button
        >
      {/each}
    </div>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 20;
  }

  .dialog {
    position: fixed;
    top: var(--sp-48);
    left: 50%;
    transform: translateX(-50%);
    z-index: 21;
  }

  .dialog:focus {
    outline: none;
  }

  .text {
    margin: 0;
    padding: var(--sp-10);
    font-family: var(--font-ui);
    color: var(--textDim);
  }

  .answers {
    justify-content: flex-end;
  }
</style>
