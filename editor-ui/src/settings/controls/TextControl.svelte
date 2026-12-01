<!-- A text field (`tu-input`): it saves on blur or Enter when the text changed, and shows the
     saved text again when the write is refused. -->
<script lang="ts">
  import type { ControlProps } from './types';

  let { entry, disabled, save }: ControlProps = $props();
  const saved = $derived(typeof entry.value === 'string' ? entry.value : '');
  /** What the field holds: the saved text until the user types, and again when the saved text changes. */
  let draft = $derived(saved);

  /** Whether a save is in flight: Enter and the blur after it save once. */
  let saving = false;

  /** Saves the draft when it differs from the saved text; a refusal restores the saved text. */
  async function commit(): Promise<void> {
    // A blank draft is an empty one: saving it resets the setting.
    const text = draft.trim() === '' ? '' : draft;
    if (saving || text === saved) {
      return;
    }
    saving = true;
    try {
      if (!(await save(text))) {
        draft = saved;
      }
    } finally {
      saving = false;
    }
  }
</script>

<label class="tu-input field">
  <input
    type="text"
    aria-label={entry.label}
    placeholder="not set"
    {disabled}
    bind:value={draft}
    onblur={() => void commit()}
    onkeydown={(event) => {
      if (event.key === 'Enter') {
        void commit();
      }
    }}
  />
</label>

<style>
  .field {
    flex: 1;
  }
</style>
