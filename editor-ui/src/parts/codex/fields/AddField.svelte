<!-- "+ field" (spec §5.6): lists the kind's fields that the record lacks, in the kind's order (the
     draft's `missing`); a pick hands the field to the panel, which shows its editor. -->
<script lang="ts">
  import type { FieldSlot } from '../../../lib/ipc/bindings';

  interface Props {
    /** The fields the record lacks, in the kind's order. */
    missing: FieldSlot[];
    /** Called with the field picked. */
    onadd: (slot: FieldSlot) => void;
  }

  let { missing, onadd }: Props = $props();
  let open = $state(false);

  function pick(slot: FieldSlot): void {
    open = false;
    onadd(slot);
  }

  function keydown(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      open = false;
    }
  }
</script>

<span class="add">
  <button
    class="tu-btn tu-btn--dashed tu-btn--sm"
    type="button"
    aria-haspopup="menu"
    aria-expanded={open}
    disabled={missing.length === 0}
    title={missing.length === 0 ? 'The record has every field of its kind' : undefined}
    onclick={() => (open = !open)}
    onkeydown={keydown}>+ field</button
  >
  {#if open && missing.length > 0}
    <div class="tu-menu menu" role="menu" aria-label="Add a field" tabindex="-1" onkeydown={keydown}>
      <div class="tu-menu__list">
        {#each missing as slot (slot.key)}
          <button class="tu-menu__item" type="button" role="menuitem" onclick={() => pick(slot)}
            ><span class="tu-menu__glyph"></span><span class="tu-menu__label">{slot.key}</span><span
            ></span></button
          >
        {/each}
      </div>
    </div>
  {/if}
</span>

<style>
  .add {
    position: relative;
    display: inline-flex;
  }

  .menu {
    top: auto;
    bottom: 100%;
  }

  .tu-menu__item {
    width: 100%;
    border-top: 0;
    border-right: 0;
    border-bottom: 0;
    background: transparent;
    text-align: left;
  }
</style>
