<!-- The head of an in-world voice block (`tu-voice__head`, Theos UI VoiceBlock): who speaks, and on
     the right the beliefs voiced and the tier's lens. Read mode's `VoiceBlock` draws it, and Write
     mode mounts it as the widget of a voice block's head line. -->
<script lang="ts">
  import type { ViewLink } from '../../lib/ipc/bindings';

  interface Props {
    /** Who speaks. */
    speaker: ViewLink;
    /** The beliefs voiced. */
    beliefs?: readonly ViewLink[];
    /** The tier, when the title names one. */
    tier?: string | null;
  }

  let { speaker, beliefs = [], tier = null }: Props = $props();
  const who = $derived(speaker.shown ?? speaker.target?.title ?? speaker.id);
  const right = $derived(
    [beliefs.map((belief) => belief.id).join(', '), tier === null ? '' : `${tier} lens`]
      .filter((part) => part !== '')
      .join(' · '),
  );
</script>

<div class="tu-voice__head">
  <span class="tu-kind" data-kind="perspective" aria-hidden="true"></span>In-world · {who}
  {#if right !== ''}<span class="tu-voice__head-right">{right}</span>{/if}
</div>
