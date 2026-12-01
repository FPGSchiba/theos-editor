<!-- A number field (spec §5.6): an inline input for an integer in the kind's range. Rust checks the
     value; a wrong one shows as a finding of the draft. -->
<script lang="ts">
  import type { FieldValue } from '../../../lib/ipc/bindings';
  import InlineInput from './InlineInput.svelte';
  import { setText, textOf, type FieldEdit } from './values';

  interface Props {
    /** The field. */
    edit: FieldEdit;
    /** Its value; `null` for a field being added. */
    value: FieldValue | null;
    /** The smallest value. */
    min: number;
    /** The largest value. */
    max: number;
  }

  let { edit, value, min, max }: Props = $props();

  /** Writes the number; an empty input of a required field is refused and keeps the old value. */
  function commit(text: string): boolean {
    const number = text.trim();
    if (number === '' && edit.required) {
      return false;
    }
    edit.onpatch([setText(edit.key, number)]);
    return true;
  }
</script>

<InlineInput
  label={edit.key}
  value={textOf(value)}
  inputmode="numeric"
  placeholder="{min}–{max}"
  oncommit={commit}
/>
