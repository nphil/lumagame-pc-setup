<script lang="ts">
  import { MediaQuery } from 'svelte/reactivity';
  import { look, PALETTES, setLook, type Scheme } from '../lib/look.svelte.ts';
  import Choice from '../ui/Choice.svelte';
  import Icon from '../ui/Icon.svelte';

  const light = new MediaQuery('prefers-color-scheme: light');
  const scheme = $derived<Scheme>(look.mode === 'auto' ? (light.current ? 'light' : 'dark') : look.mode);
</script>

<Choice
  label="Light or dark"
  options={[
    ['light', 'Light'],
    ['dark', 'Dark'],
    ['auto', 'Follow my device'],
  ]}
  value={look.mode}
  onpick={(mode) => setLook({ mode })}
/>

<div role="radiogroup" aria-label="Colours">
  {#each PALETTES[scheme] as [id, name] (id)}
    <button type="button" role="radio" aria-checked={look[scheme] === id} onclick={() => setLook({ [scheme]: id })}>
      <span class="swatch" data-theme={id}>
        <span class="dot"></span><span class="dot second"></span><span class="dot third"></span>
        {#if look[scheme] === id}<span class="on"><Icon name="check" /></span>{/if}
      </span>
      {name}
    </button>
  {/each}
</div>

<style>
  [aria-label='Colours'] {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 8rem), 1fr));
    gap: var(--lu-space-3);
    margin-top: var(--lu-space-4);
  }

  button {
    display: grid;
    gap: var(--lu-space-2);
    justify-items: start;
    padding: var(--lu-space-2);
    border-radius: var(--lu-radius-row);
    border: 1px solid transparent;
    font-size: var(--lu-type-caption);
    font-weight: 650;
    text-align: left;
  }

  button[aria-checked='true'] {
    background: var(--lu-raised);
    border-color: var(--lu-edge-raised);
    box-shadow: var(--lu-shadow-raised);
  }

  .swatch {
    display: flex;
    align-items: center;
    gap: var(--lu-space-2);
    width: 100%;
    height: 3.25rem;
    padding-inline: var(--lu-space-3);
    border-radius: var(--lu-radius-control);
    background: var(--pal-canvas);
    border: 1px solid var(--pal-edge-raised);
    color: var(--pal-ink);
  }

  .dot {
    width: 1rem;
    height: 1rem;
    border-radius: var(--lu-radius-pill);
    background: var(--pal-accent);
  }

  .second {
    background: var(--pal-positive);
  }

  .third {
    background: var(--pal-warning);
  }

  .on {
    display: grid;
    margin-left: auto;
  }
</style>
