<script lang="ts">
  import { ICONS, type IconName } from './icons.ts';
  let { name }: { name: IconName } = $props();
</script>

<span class="icon" aria-hidden="true">{@html ICONS[name]}</span>

<style>
  .icon {
    display: inline-grid;
    width: 1.25em;
    height: 1.25em;
    flex: none;
  }

  .icon :global(svg) {
    width: 100%;
    height: 100%;
    stroke-width: 1.85;
  }
</style>
