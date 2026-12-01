<!-- Settings without a project (P14 §5.10): Start's side nav opens it. It draws the windows of the
     Settings preset in Start's main area, which is the user scope only: Project is disabled while
     no project is open. -->
<script lang="ts">
  import Dock from '../shell/Dock.svelte';
  import { settings } from '../parts/settings/preset';
</script>

<div class="settings" data-start-settings>
  <Dock split={settings.windows} />
</div>

<style>
  .settings {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
  }
</style>
