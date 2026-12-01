<!-- A folder: its path as text, and Browse… for the OS folder dialog. Both save when they change. -->
<script lang="ts">
  import { failureText } from '../../lib/ipc/client';
  import { pickFolder } from '../../lib/ipc/dialog';
  import { settings } from '../../lib/state/settings.svelte';
  import TextControl from './TextControl.svelte';
  import type { ControlProps } from './types';

  let props: ControlProps = $props();

  /** What the backend's folder state says, in words. */
  const FOLDER_TEXT = { exists: 'exists', missing: 'missing', not_set: 'not set' } as const;

  /** Asks for a folder and saves it; a cancelled dialog changes nothing. */
  async function browse(): Promise<void> {
    try {
      const folder = await pickFolder(props.entry.label);
      if (folder !== null) {
        await props.save(folder);
      }
    } catch (failure) {
      settings.refused[props.entry.key] = `The folder dialog failed: ${failureText(failure)}`;
    }
  }
</script>

<TextControl {...props} />
<button
  class="tu-btn tu-btn--secondary"
  type="button"
  disabled={props.disabled}
  onclick={() => void browse()}>Browse…</button
>
<span
  class="tu-label tu-label--xs state"
  class:missing={props.entry.folder === 'missing'}
  data-folder-state>{FOLDER_TEXT[props.entry.folder ?? 'not_set']}</span
>

<style>
  .state {
    flex-basis: 100%;
    color: var(--textDim);
  }

  .state.missing {
    color: var(--sig-warn);
  }
</style>
