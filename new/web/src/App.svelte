<script lang="ts">
  import { onMount } from 'svelte';
  import { short } from './lib/format.ts';
  import { store } from './lib/store.svelte.ts';
  import { openPanel } from './lib/ui.svelte.ts';
  import { running } from './lib/updates.ts';
  import Button from './ui/Button.svelte';
  import Icon from './ui/Icon.svelte';
  import Panel from './views/Panel.svelte';
  import Sheet from './views/Sheet.svelte';
  import Start from './views/Start.svelte';
  import Stranger from './views/Stranger.svelte';

  onMount(() => {
    store.start();
    return store.stop;
  });

  // Spoken when a step begins and when a version arrives, not at every percent.
  const heard = $derived.by(() => {
    const busy = running(store.data.parts);
    if (busy) return `${short(busy)}: ${busy.progress!.step}`;
    const [id, words] = Object.entries(store.said)[0] ?? [];
    const part = store.data.parts?.find((p) => p.id === id);
    return part ? `${short(part)}: ${words}` : '';
  });

  // Checks and screenshots wait for this: everything the first screen needs has arrived.
  $effect(() => {
    if (store.link === 'stranger' || store.link === 'offline' || (store.data.now && store.data.devices)) document.body.dataset.ready = '1';
  });
</script>

{#if store.link === 'stranger'}
  <Stranger />
{:else}
  <div class="app">
    <p class="sr" role="status">{heard}</p>
    <div class="page">
      <header>
        <span class="mark"><Icon name="gamepad" /><span class="sr">LumaGame PC</span></span>
        <Button icon="settings" label="Devices and look" onclick={() => openPanel('devices')} />
      </header>
      <main>
        <Start />
        <Sheet />
      </main>
    </div>
  </div>
  <Panel />
{/if}

<style>
  .app {
    container: app / inline-size;
    min-height: 100dvh;
    background:
      radial-gradient(60rem 40rem at 12% 0%, var(--lu-glow-accent), transparent 70%),
      radial-gradient(50rem 36rem at 88% 100%, var(--lu-glow-positive), transparent 70%);
  }

  .page {
    max-width: 104rem;
    margin-inline: auto;
    padding-bottom: env(safe-area-inset-bottom);
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--lu-space-4);
    min-height: 5rem;
    padding: max(var(--lu-space-3), env(safe-area-inset-top)) var(--lu-space-4) var(--lu-space-3);
  }

  .mark {
    display: flex;
    align-items: center;
    gap: var(--lu-space-3);
    font-weight: 750;
    color: var(--lu-ink-2);
  }

  main {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--lu-space-6);
    padding: 0 var(--lu-space-2) var(--lu-space-2);
  }

  @container app (min-width: 56em) {
    header {
      min-height: 6rem;
      padding-inline: 2.25rem var(--lu-space-7);
    }

    main {
      grid-template-columns: minmax(0, 1fr) clamp(28rem, 49.5cqi, 46rem);
      align-items: start;
      gap: var(--lu-space-8);
      padding: 0 var(--lu-space-8) 0 0;
    }
  }
</style>
