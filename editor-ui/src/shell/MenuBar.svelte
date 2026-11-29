<!-- The in-window menu bar (`tu-menubar`, Windows and Linux; P51 §5.4, design/theos-ui/components/
     MenuBar): File, Edit, View, Go, Help, drawn from the resolved menus. It follows the WAI-ARIA
     menubar pattern; the keys are the model's (menubar-model.ts), the state is shared with the
     shell's key listener (state/menubar.svelte.ts). The focus is on the focused label, or on the
     open menu's list. A press outside the menu (a capture-phase `pointerdown` on the window, since
     Tauri's drag script swallows `mousedown` in a drag region) and the window losing the focus
     close it. -->
<script lang="ts">
  import { onMount } from 'svelte';

  import { runCommand } from '../lib/commands';
  import {
    clickMenu,
    clickRow,
    hoverMenu,
    hoverRow,
    IDLE,
    press,
    type Outcome,
  } from '../lib/menubar-model';
  import type { ResolvedMenu } from '../lib/menus';
  import { bar, enterBar, leaveBar } from '../lib/state/menubar.svelte';
  import Menu from './Menu.svelte';

  interface Props {
    menus: ResolvedMenu[];
  }

  let { menus }: Props = $props();

  let nav: HTMLElement | undefined = $state();
  const labelId = (id: string): string => `menubar-item-${id}`;
  const listId = (id: string): string => `menu-list-${id}`;
  const current = $derived(menus[bar.top]);

  /** Applies what a press or a click did: the new state, and the command it chose, if any. */
  function apply({ state, run, restore }: Outcome): void {
    if (state.active) {
      enterBar(state);
    } else {
      leaveBar(restore === true);
    }
    if (run !== undefined) {
      runCommand(run);
    }
  }

  /** The bar's keys, from a label or from the open menu's list. */
  function onkeydown(event: KeyboardEvent): void {
    if (event.altKey || event.ctrlKey || event.metaKey || event.isComposing) {
      return;
    }
    const outcome = press(menus, bar, event.key);
    if (outcome.handled) {
      event.preventDefault();
      event.stopPropagation();
    }
    apply(outcome);
  }

  /** A Space or Enter that opened a menu must not also click the label it was pressed on. */
  function onkeyup(event: KeyboardEvent): void {
    if (event.key === ' ' || event.key === 'Enter') {
      event.preventDefault();
    }
  }

  /** The bar gets the focus by Tab: it is then active, on the label that has it. */
  function onfocusin(event: FocusEvent): void {
    if (bar.active) {
      return;
    }
    const label = event.target instanceof Element ? event.target.closest('[data-menu]') : null;
    if (label instanceof HTMLElement) {
      enterBar({ ...IDLE, active: true, top: Number(label.dataset['menu']) }, event.relatedTarget);
    }
  }

  // The focus follows the state: the open submenu's list, the open menu's list, else the label.
  $effect(() => {
    if (!bar.active || current === undefined) {
      return;
    }
    const id =
      bar.open && bar.sub !== null
        ? `${listId(current.id)}-sub`
        : bar.open
          ? listId(current.id)
          : labelId(current.id);
    document.getElementById(id)?.focus({ preventScroll: true });
  });

  onMount(() => {
    /** A press outside the bar closes the menu; the page element pressed takes the focus itself. */
    const outside = (event: PointerEvent): void => {
      if (bar.active && !(event.target instanceof Node && nav?.contains(event.target))) {
        leaveBar(false);
      }
    };
    const blur = (): void => {
      if (bar.active) {
        leaveBar(false);
      }
    };
    window.addEventListener('pointerdown', outside, true);
    window.addEventListener('blur', blur);
    return () => {
      window.removeEventListener('pointerdown', outside, true);
      window.removeEventListener('blur', blur);
    };
  });
</script>

{#snippet name(menu: ResolvedMenu)}
  {@const at = menu.label.toLowerCase().indexOf(menu.accessKey.toLowerCase())}
  {menu.label.slice(0, at)}<span class="tu-menubar__key">{menu.label.slice(at, at + 1)}</span
  >{menu.label.slice(at + 1)}
{/snippet}

<!-- A div: svelte's a11y check rejects the design reference's `<nav role="menubar">`; the bar is not a tab stop itself, its
     labels are. -->
<div
  bind:this={nav}
  class="tu-menubar"
  class:is-keys={bar.active && bar.keys}
  role="menubar"
  aria-label="Main menu"
  tabindex="-1"
  {onkeyup}
  {onfocusin}
>
  {#each menus as menu, index (menu.id)}
    {@const open = bar.active && bar.open && bar.top === index}
    <span class="tu-menubar__slot">
      <button
        id={labelId(menu.id)}
        class="tu-menubar__item"
        class:is-open={open}
        class:is-focused={bar.active && !bar.open && bar.top === index}
        type="button"
        role="menuitem"
        tabindex={bar.top === index ? 0 : -1}
        aria-label={menu.label}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? listId(menu.id) : undefined}
        data-menu={index}
        {onkeydown}
        onclick={() => apply({ state: clickMenu(menus, bar, index), handled: true })}
        onpointerenter={() => enterBar(hoverMenu(menus, bar, index))}
        >{@render name(menu)}</button
      >
      {#if open}
        <Menu
          id={listId(menu.id)}
          label={menu.label}
          items={menu.items}
          active={bar.row}
          subOpen={bar.sub !== null}
          subActive={bar.sub}
          onclickrow={(row, sub) => apply(clickRow(menus, bar, row, sub))}
          onhoverrow={(row, sub) => enterBar(hoverRow(menus, bar, row, sub))}
          {onkeydown}
        />
      {/if}
    </span>
  {/each}
</div>
