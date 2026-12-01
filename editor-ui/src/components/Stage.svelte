<!-- A stage (CE-39.5): 3D viewports and map stages stay on Grid Noir whatever the theme is. The
     tokens of Grid Noir are set on this element, so everything inside reads them. -->
<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    /** What the stage holds. */
    children: Snippet;
  }

  let { children }: Props = $props();
</script>

<div class="stage" data-theme="grid-noir">
  {@render children()}
</div>
