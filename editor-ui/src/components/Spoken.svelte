<!-- Text for a screen reader only: it takes no space on screen, where a glyph or colour says it. -->
<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    /** The text. */
    children: Snippet;
  }

  let { children }: Props = $props();
</script>

<span class="spoken-box"><span class="spoken">{@render children()}</span></span>

<style>
  /* The box is the span's containing block: inside a scrolling window body, so the body clips the
     span and its place never stretches the page. */
  .spoken-box {
    position: relative;
  }

  .spoken {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
