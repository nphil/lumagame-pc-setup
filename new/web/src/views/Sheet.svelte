<script lang="ts">
  import { ago } from '../lib/format.ts';
  import { updatable } from '../lib/headline.ts';
  import { store } from '../lib/store.svelte.ts';
  import { showTab, TABS, ui, type Tab } from '../lib/ui.svelte.ts';
  import Games from './Games.svelte';
  import Ideas from './Ideas.svelte';
  import Tweaks from './Tweaks.svelte';
  import Updates from './Updates.svelte';

  const waiting = $derived(updatable(store.data.parts).length);

  // Picked once, from what there is at the start: an update done later must not pull the page away.
  $effect(() => {
    if (!ui.tab && store.data.parts) ui.tab = waiting ? 'updates' : 'games';
  });
  const tab = $derived<Tab>(ui.tab ?? 'games');
  const index = $derived(TABS.findIndex(([id]) => id === tab));
  const offline = $derived(store.link === 'offline');
  const stale = $derived(offline && !store.restarting);

  let bar: HTMLDivElement;
  let body: HTMLDivElement;
  function select(id: Tab) {
    showTab(id);
    body.scrollTop = 0;
  }
  function keys(e: KeyboardEvent) {
    const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    const next = (index + step + TABS.length) % TABS.length;
    select(TABS[next][0]);
    bar.querySelectorAll('button')[next].focus();
  }
</script>

<div class="sheet">
  <div class="tabs" role="tablist" aria-label="Sections" tabindex="-1" bind:this={bar} onkeydown={keys}>
    <span class="pill" style:--i={index} style:--col={index % 2} style:--row={Math.floor(index / 2)}></span>
    {#each TABS as [id, name] (id)}
      <button type="button" role="tab" id="tab-{id}" aria-controls="panel" aria-selected={tab === id} tabindex={tab === id ? 0 : -1} onclick={() => select(id)}>
        {name}
        {#if id === 'updates' && waiting}<span class="count num">{waiting}<span class="sr"> ready</span></span>{/if}
      </button>
    {/each}
  </div>

  {#if stale && store.heard}
    <p class="stale">Last seen {ago(store.heard)}</p>
  {/if}

  <div class="body" id="panel" role="tabpanel" aria-labelledby="tab-{tab}" bind:this={body} inert={offline}>
    {#if offline && !store.data.parts}
      <p class="empty">Nothing to show until the PC answers.</p>
    {:else if tab === 'games'}
      <Games />
    {:else if tab === 'updates'}
      <Updates />
    {:else if tab === 'tweaks'}
      <Tweaks />
    {:else}
      <Ideas />
    {/if}
  </div>
</div>

<style>
  .sheet {
    display: flex;
    flex-direction: column;
    min-width: 0;
    container: sheet / inline-size;
    background: var(--lu-sheet);
    border: 1px solid var(--lu-edge);
    border-radius: var(--lu-radius-sheet);
    box-shadow: var(--lu-shadow-rest);
  }

  .tabs {
    position: sticky;
    top: 0;
    z-index: 2;
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    /* The sliding pill must never widen the page, not even mid-way. */
    overflow-x: clip;
    margin: 0;
    padding: var(--lu-space-3) var(--lu-space-2) var(--lu-space-2);
    background: var(--lu-sheet);
    border-radius: var(--lu-radius-sheet) var(--lu-radius-sheet) 0 0;
  }

  .pill,
  button {
    min-height: var(--lu-target);
  }

  .pill {
    position: absolute;
    top: var(--lu-space-3);
    left: var(--lu-space-2);
    width: calc((100% - 2 * var(--lu-space-2)) / 4);
    height: var(--lu-target);
    border-radius: var(--lu-radius-pill);
    background: var(--lu-raised);
    box-shadow: var(--lu-shadow-raised);
    transform: translateX(calc(var(--i) * 100%));
    transition: transform var(--lu-motion-spring) var(--lu-ease);
  }

  button {
    position: relative;
    display: flex;
    flex-wrap: wrap;
    align-content: center;
    align-items: center;
    justify-content: center;
    gap: 0 0.4em;
    padding-inline: var(--lu-space-1);
    border-radius: var(--lu-radius-pill);
    font-weight: 600;
    font-size: var(--lu-type-label);
    color: var(--lu-ink-2);
    transition: color var(--lu-motion-label) linear;
  }

  button[aria-selected='true'] {
    color: var(--lu-ink);
  }

  .count {
    display: inline-grid;
    place-items: center;
    min-width: 1.35rem;
    height: 1.35rem;
    padding-inline: 0.3rem;
    border-radius: var(--lu-radius-pill);
    background: var(--lu-accent-fill);
    color: var(--lu-accent-fill-ink);
    font-size: var(--lu-type-caption);
    font-weight: 800;
  }

  .stale {
    padding: 0 var(--lu-inset-card) var(--lu-space-2);
    color: var(--lu-warning);
  }

  .body {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 16rem;
    padding-bottom: var(--lu-space-3);
    overscroll-behavior: contain;
  }

  .empty {
    padding: var(--lu-space-7) var(--lu-inset-card);
    color: var(--lu-ink-2);
  }

  /* A phone: smaller words, so the count stays beside its tab's name. */
  @container sheet (max-width: 24rem) {
    .tabs {
      padding-inline: var(--lu-space-1);
    }

    .pill {
      left: var(--lu-space-1);
      width: calc((100% - 2 * var(--lu-space-1)) / 4);
    }

    button {
      gap: 0 0.25em;
      padding-inline: 0;
      font-size: var(--lu-type-caption);
    }

    .count {
      min-width: 1.15rem;
      height: 1.15rem;
      padding-inline: 0.2rem;
    }
  }

  /* Large text on a narrow screen: two rows of tabs instead of cut words. */
  @container sheet (max-width: 18rem) {
    .tabs {
      grid-template-columns: repeat(2, 1fr);
    }

    .pill {
      width: calc((100% - 2 * var(--lu-space-1)) / 2);
      transform: translate(calc(var(--col) * 100%), calc(var(--row) * 100%));
    }
  }

  @container app (min-width: 56em) {
    .sheet {
      position: sticky;
      top: var(--lu-space-4);
      height: calc(100dvh - 6rem - 2.75rem);
      min-height: 34rem;
      max-height: 62rem;
      overflow: hidden;
    }

    /* Room to spare: the tabs keep to the left, as wide as their words ask. */
    .tabs {
      position: static;
      grid-template-columns: repeat(4, minmax(0, 7.75rem));
      padding: var(--lu-space-5) var(--lu-space-5) var(--lu-space-3);
      background: none;
    }

    .pill {
      top: var(--lu-space-5);
      left: var(--lu-space-5);
      width: min(7.75rem, calc((100% - 2 * var(--lu-space-5)) / 4));
    }

    .body {
      min-height: 0;
      overflow-y: auto;
      scrollbar-width: thin;
    }
  }
</style>
