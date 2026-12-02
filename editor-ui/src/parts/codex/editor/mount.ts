// Svelte components inside CodeMirror widgets (spec §4.2): Write mode's widgets mount P11's
// components with Svelte 5's `mount` and take them down with `unmount`, so the editor draws the
// same chips and blocks as Read mode. A widget equals another of the same component with the same
// props (callbacks aside), so CodeMirror keeps an unchanged component instead of mounting it anew.
// Every widget host is out of spell check (spec §5.2).

import { WidgetType } from '@codemirror/view';
import { mount, unmount, type Component } from 'svelte';

/** The unmount of the component in each widget host on screen. */
const mounted = new WeakMap<HTMLElement, () => void>();

/** A widget that mounts a Svelte component. */
class SvelteWidget<Props extends Record<string, unknown>> extends WidgetType {
  /** The props as JSON: callbacks drop out, so they do not make two draws differ. */
  private readonly drawn: string;

  constructor(
    readonly component: Component<Props>,
    readonly props: Props,
    readonly className: string,
  ) {
    super();
    this.drawn = JSON.stringify(props);
  }

  override eq(other: WidgetType): boolean {
    return (
      other instanceof SvelteWidget &&
      other.component === this.component &&
      other.className === this.className &&
      other.drawn === this.drawn
    );
  }

  override toDOM(): HTMLElement {
    const host = document.createElement('span');
    host.className = this.className;
    host.setAttribute('spellcheck', 'false');
    const instance = mount(this.component, { target: host, props: this.props });
    mounted.set(host, () => void unmount(instance));
    return host;
  }

  /** CodeMirror may hand the element of an equal widget on to a newer one: found by element. */
  override destroy(dom: HTMLElement): void {
    mounted.get(dom)?.();
    mounted.delete(dom);
  }

  /** The editor handles events on the widget, so a click puts the caret beside it. */
  override ignoreEvent(): boolean {
    return false;
  }
}

/** A widget that mounts `component` with `props` in a `span` of the class `className`. */
export function mountSvelte<Props extends Record<string, unknown>>(
  component: Component<Props>,
  props: Props,
  className: string,
): WidgetType {
  return new SvelteWidget(component, props, className);
}
