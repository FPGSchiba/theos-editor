<!-- The bar over a record whose file changed or went on disk (P12 §5.8, §5.9). A dirty tab whose
     file changed offers Merge, Compare and Keep mine; a dirty tab whose file was deleted says that
     its text can still be copied and that restoring the file lets it save again. -->
<script lang="ts">
  import Button from '../../components/Button.svelte';
  import { compareOffer, keepMine, mergeOffer } from './editor/external';
  import { offerOf, offerText } from './editor/offers.svelte';
  import type { Session } from './editor/session.svelte';

  interface Props {
    /** The session of the record tab. */
    session: Session;
    /** The record's id, which the bar names. */
    id: string;
  }

  let { session, id }: Props = $props();

  const offer = $derived(offerOf(session.key));
</script>

{#if session.deleted}
  <div class="merge-bar tu-instrument" role="status">
    <span class="text"
      >{id} was deleted on disk. Your text stays here to copy, but it cannot be saved until the file
      is restored (for example from git).</span
    >
  </div>
{:else if offer !== undefined && offer.compare === null}
  <div class="merge-bar tu-instrument" role="status">
    <span class="text">{offerText(id)}</span>
    <span class="actions">
      <Button variant="accent" onclick={() => void mergeOffer(session)}>Merge</Button>
      <Button onclick={() => compareOffer(session)}>Compare</Button>
      <Button
        variant="ghost"
        title="Keeps your text; the next save overwrites the version on disk"
        onclick={() => keepMine(session)}>Keep mine</Button
      >
    </span>
  </div>
{/if}

<style>
  .merge-bar {
    display: flex;
    align-items: center;
    gap: var(--sp-12);
    padding: var(--sp-6) var(--sp-24);
    border-bottom: 1px solid var(--border);
    border-left: 2px solid var(--sig-attention);
    background: var(--panel2);
  }

  .text {
    flex: 1;
    color: var(--text);
  }

  .actions {
    display: flex;
    gap: var(--sp-8);
  }
</style>
