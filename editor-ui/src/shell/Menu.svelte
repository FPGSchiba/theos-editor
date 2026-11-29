<!-- One menu of the menu bar (`tu-menu`, P51 §5.4, design/theos-ui/components/MenuBar): the popup
     with its list of rows and, beside it, the submenu of the highlighted row when that is open. The
     rows come resolved from the command table. `role="menu"` is on the list, the submenu is a
     sibling of the list inside the popup, so the list's own scrolling never clips it. The focus
     stays on the list; `aria-activedescendant` names the highlighted row. -->
<script lang="ts">
  import Menu from './Menu.svelte';
  import type { ResolvedEntry } from '../lib/menus';

  interface Props {
    /** The id of the list; its rows are `<id>-row-<index>`. */
    id: string;
    /** The accessible name of the list. */
    label: string;
    items: readonly ResolvedEntry[];
    /** The highlighted row, or `null`. */
    active: number | null;
    /** Whether the submenu of the active row is open (a top-level menu only). */
    subOpen?: boolean;
    /** The highlighted row of the open submenu. */
    subActive?: number | null;
    /** Draws this menu as a submenu: beside its parent row, placed by `subTop`. */
    sub?: boolean;
    /** The offset of the parent row, `--sub-top` (px). */
    subTop?: number;
    /** A click on row `row` (and on row `subRow` of its submenu). */
    onclickrow: (row: number, subRow?: number) => void;
    /** The pointer over row `row` (and over row `subRow` of its submenu). */
    onhoverrow: (row: number, subRow?: number) => void;
    /** The keys pressed while the list has the focus. */
    onkeydown: (event: KeyboardEvent) => void;
  }

  let {
    id,
    label,
    items,
    active,
    subOpen = false,
    subActive = null,
    sub = false,
    subTop = 0,
    onclickrow,
    onhoverrow,
    onkeydown,
  }: Props = $props();

  const rowId = (index: number): string => `${id}-row-${index}`;
  const subId = $derived(`${id}-sub`);
  const activeEntry = $derived(active === null ? undefined : items[active]);
  const opened = $derived(subOpen && activeEntry?.kind === 'submenu' ? activeEntry : null);

  /** Passes a click on a row (the list takes the clicks of its rows) to `onclickrow`. */
  function onclick(event: MouseEvent): void {
    const row = event.target instanceof Element ? event.target.closest('[data-index]') : null;
    if (row instanceof HTMLElement) {
      onclickrow(Number(row.dataset['index']));
    }
  }

  let popup: HTMLElement | undefined = $state();
  let list: HTMLElement | undefined = $state();
  /** `--sub-top` of the submenu: its parent row's place in this popup, minus its own inset (the popup's border and its list's padding). */
  let childTop = $state(0);
  /** `--sub-shift` of this submenu (px), so it ends inside the window. */
  let shift = $state(0);

  /** The list's scroll offset, so the submenu follows its row when the list scrolls. */
  let scrolled = $state(0);

  /** The space above a menu's first row, as the stylesheet has it: the popup's border and the list's padding. */
  function inset(of: HTMLElement): number {
    const items = of.querySelector<HTMLElement>(':scope > .tu-menu__list');
    return parseFloat(getComputedStyle(of).borderTopWidth) + parseFloat(items === null ? '0' : getComputedStyle(items).paddingTop);
  }

  // The submenu's top follows its row, whatever the list has scrolled. Its inset is read from the
  // submenu's own popup (rendered in this one), so the two menus never have to share a style.
  $effect(() => {
    if (opened === null || active === null || list === undefined || popup === undefined) {
      return;
    }
    const row = list.querySelector<HTMLElement>(`#${CSS.escape(rowId(active))}`);
    const child = popup.querySelector<HTMLElement>(':scope > .tu-menu__sub');
    if (row !== null) {
      childTop = row.offsetTop - scrolled - inset(child ?? popup);
    }
  });

  // A submenu that would cross the window's right edge moves left until its edge meets it. Its
  // natural right edge is where it opens without a shift: its parent's inner right edge, its own
  // margin and its width, so the result never depends on a shift already applied.
  $effect(() => {
    const parent = popup?.offsetParent;
    if (!sub || popup === undefined || !(parent instanceof HTMLElement)) {
      return;
    }
    const inner = parent.getBoundingClientRect().left + parent.clientLeft + parent.clientWidth;
    const natural = inner + parseFloat(getComputedStyle(popup).marginLeft) + popup.offsetWidth;
    shift = Math.max(0, natural - window.innerWidth);
  });

  // The highlighted row stays in view as the arrows move it. Only the list scrolls: scrollIntoView
  // would also scroll the page sideways when a submenu still sticks out of the window.
  $effect(() => {
    if (active === null || list === undefined) {
      return;
    }
    const row = list.querySelector<HTMLElement>(`#${CSS.escape(rowId(active))}`);
    if (row === null) {
      return;
    }
    const top = row.offsetTop - list.offsetTop;
    if (top < list.scrollTop) {
      list.scrollTop = top;
    } else if (top + row.offsetHeight > list.scrollTop + list.clientHeight) {
      list.scrollTop = top + row.offsetHeight - list.clientHeight;
    }
  });
</script>

<div
  bind:this={popup}
  class="tu-menu"
  class:tu-menu__sub={sub}
  style:--sub-top={sub ? `${subTop}px` : undefined}
  style:--sub-shift={sub ? `${shift}px` : undefined}
>
  <div
    bind:this={list}
    {id}
    class="tu-menu__list"
    role="menu"
    aria-label={label}
    tabindex="-1"
    aria-activedescendant={active === null ? undefined : rowId(active)}
    {onclick}
    {onkeydown}
    onscroll={() => (scrolled = list?.scrollTop ?? 0)}
  >
    {#each items as entry, index (index)}
      {#if entry.kind === 'separator'}
        <div class="tu-menu__sep" role="separator"></div>
      {:else if entry.kind === 'group'}
        <div class="tu-menu__group" role="presentation">{entry.label}</div>
      {:else if entry.kind === 'submenu'}
        <div
          id={rowId(index)}
          class="tu-menu__item"
          class:is-active={index === active}
          class:is-disabled={!entry.enabled}
          role="menuitem"
          tabindex="-1"
          aria-haspopup="menu"
          aria-expanded={opened !== null && active === index}
          aria-controls={opened !== null && active === index ? `${id}-sub` : undefined}
          aria-disabled={entry.enabled ? undefined : 'true'}
          data-index={index}
          onpointerenter={() => onhoverrow(index)}
        >
          <span class="tu-menu__glyph"></span><span class="tu-menu__label">{entry.label}</span><span
            class="tu-menu__more">▸</span
          >
        </div>
      {:else}
        <div
          id={rowId(index)}
          class="tu-menu__item"
          class:is-active={index === active}
          class:is-current={entry.checked === true}
          class:is-disabled={!entry.enabled}
          role={entry.checked === undefined ? 'menuitem' : 'menuitemradio'}
          tabindex="-1"
          aria-checked={entry.checked}
          aria-disabled={entry.enabled ? undefined : 'true'}
          data-index={index}
          onpointerenter={() => onhoverrow(index)}
        >
          <span class="tu-menu__glyph">{entry.glyph}</span><span class="tu-menu__label"
            >{entry.label}{#if entry.phase !== undefined}<span class="tu-menu__phase"
                >arrives with {entry.phase}</span
              >{/if}</span
          ><span class="tu-menu__keys">{entry.keys}</span>
        </div>
      {/if}
    {/each}
  </div>
  {#if opened !== null}
    <Menu
      id={subId}
      label={opened.label}
      items={opened.items}
      active={subActive}
      sub
      subTop={childTop}
      onclickrow={(subRow) => onclickrow(active ?? 0, subRow)}
      onhoverrow={(subRow) => onhoverrow(active ?? 0, subRow)}
      {onkeydown}
    />
  {/if}
</div>

<style>
  /* Window chrome text is never selectable. */
  .tu-menu {
    -webkit-user-select: none;
    user-select: none;
  }

  /* The focus is on the list, with the highlighted row named by aria-activedescendant. */
  .tu-menu__list:focus {
    outline: none;
  }
</style>
