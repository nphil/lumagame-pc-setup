<script lang="ts">
  import Icon from './Icon.svelte';

  let { src }: { src: string | undefined } = $props();
  let broken = $state<string | null>(null);
</script>

<!-- Decorative: the game's name stands beside every cover. -->
{#if src && broken !== src}
  <img {src} alt="" loading="lazy" decoding="async" onerror={() => (broken = src ?? null)} />
{:else}
  <span class="none"><Icon name="gamepad" /></span>
{/if}

<style>
  img,
  .none {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .none {
    display: grid;
    place-items: center;
    background: var(--lu-well);
    color: var(--lu-ink-2);
  }
</style>
