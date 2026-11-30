<!-- An inline input of the side panel (spec §5.6): committed on Enter or blur when its text
     changed, cancelled on Escape, which puts the value back. A commit the field refuses puts the
     value back too. -->
<script lang="ts">
  interface Props {
    /** The accessible name, such as the field's key. */
    label: string;
    /** The value as the draft has it. */
    value: string;
    /** What the empty input shows. */
    placeholder?: string;
    /** `numeric` brings up a number keyboard; the text stays text. */
    inputmode?: 'text' | 'numeric';
    /** Called with the new text; `false` refuses it, and the input shows the value again. */
    oncommit: (text: string) => boolean | void;
  }

  let { label, value, placeholder, inputmode = 'text', oncommit }: Props = $props();

  /** The text in the input; a new value from the draft replaces it. */
  let text = $derived(value);
  /** The text last committed, so Enter and the blur after it send it once. */
  let sent: string | null = null;

  function commit(): void {
    if (text === value || text === sent) {
      return;
    }
    if (oncommit(text) === false) {
      text = value;
      return;
    }
    sent = text;
  }

  function keydown(event: KeyboardEvent): void {
    if (event.key === 'Enter') {
      event.preventDefault();
      commit();
    } else if (event.key === 'Escape') {
      event.preventDefault();
      text = value;
      (event.currentTarget as HTMLInputElement).blur();
    }
  }
</script>

<span class="tu-input field">
  <input
    type="text"
    aria-label={label}
    {placeholder}
    {inputmode}
    spellcheck="false"
    bind:value={text}
    oninput={() => (sent = null)}
    onkeydown={keydown}
    onblur={commit}
  />
</span>

<style>
  .field {
    flex: 1;
    min-width: 0;
    height: auto;
  }
</style>
