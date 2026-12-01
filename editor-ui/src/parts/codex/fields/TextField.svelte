<!-- A text field (spec §5.6): an inline input written as text. A field the kind does not know is
     edited the same way. -->
<script lang="ts">
  import type { FieldValue } from '../../../lib/ipc/bindings';
  import InlineInput from './InlineInput.svelte';
  import { setText, textOf, type FieldEdit } from './values';

  interface Props {
    /** The field. */
    edit: FieldEdit;
    /** Its value; `null` for a field being added. */
    value: FieldValue | null;
  }

  let { edit, value }: Props = $props();
</script>

<InlineInput
  label={edit.key}
  value={textOf(value)}
  oncommit={(text) => edit.onpatch([setText(edit.key, text)])}
/>
