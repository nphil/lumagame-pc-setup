<script lang="ts">
  import { updatable } from '../lib/headline.ts';
  import { store } from '../lib/store.svelte.ts';
  import type { Part } from '../lib/types.ts';
  import Button from '../ui/Button.svelte';
  import Cover from '../ui/Cover.svelte';
  import Icon from '../ui/Icon.svelte';
  import { partIcon } from '../ui/icons.ts';
  import Row from '../ui/Row.svelte';

  // What is waiting comes first.
  const rows = $derived.by(() => {
    const parts = store.data.parts ?? [];
    const ready = new Set(updatable(parts));
    return [...ready, ...parts.filter((p) => !ready.has(p))];
  });

  const art = (p: Part) => (p.kind === 'game' ? store.data.games?.find((g) => g.part === p.id)?.art.portrait : undefined);

  function line(p: Part): string {
    const key = `part:${p.id}`;
    if (store.refused[key]) return store.refused[key];
    if (p.state === 'update' && p.newest) return `${p.installed ?? ''} → ${p.newest}${p.minutes ? ` · about ${p.minutes} min` : ''}`;
    if (p.state === 'off') return 'Off';
    return p.installed ?? p.what;
  }
  const send = (p: Part, what: 'undo' | 'on') => store.act(`part:${p.id}`, `/parts/${encodeURIComponent(p.id)}/${what}`, { topic: 'parts' });
</script>

{#if !store.data.parts}
  <p class="quiet">Checking what is installed.</p>
{:else}
  <ul>
    {#each rows as p (p.id)}
      {const key = $derived(`part:${p.id}`)}
      <Row title={p.name} line={line(p)} alert={Boolean(store.refused[key])} hot={p.state === 'update'}>
        {#snippet tile()}
          {#if art(p)}<Cover src={art(p)} />{:else}<Icon name={partIcon(p.id, p.kind)} />{/if}
        {/snippet}
        {#snippet end()}
          {#if store.mayChange && p.can.includes('undo')}
            <Button icon="undo" label="Undo {p.name}" busy={key in store.busy} onclick={() => send(p, 'undo')} />
          {/if}
          {#if p.state === 'update' && p.can.includes('update') && store.mayChange}
            <Button
              tone={p.kind === 'driver' || p.kind === 'firmware' ? 'quiet' : 'soft'}
              text="Update"
              label="Update {p.name}"
              busy={key in store.busy}
              onclick={() => store.update([p.id])}
            />
          {:else if p.state === 'off' && p.can.includes('on') && store.mayChange}
            <Button text="Turn on" label="Turn on {p.name}" busy={key in store.busy} onclick={() => send(p, 'on')} />
          {:else}
            <span class="state {p.state}">
              {#if p.state === 'ok'}<Icon name="circle-check" /><span class="sr">Up to date</span>
              {:else if p.state === 'update'}<Icon name="arrow-down" /><span class="sr">Update ready</span>{/if}
            </span>
          {/if}
        {/snippet}
      </Row>
    {/each}
  </ul>
  {#if rows.some((p) => p.can.includes('update') || p.can.includes('undo'))}
    <p class="quiet foot"><Icon name="shield-check" />The old version stays until the new one has started.</p>
  {/if}
{/if}

<style>
  ul {
    border-top: 1px solid var(--lu-line);
  }

  .quiet {
    padding: var(--lu-space-7) var(--lu-inset-card);
    color: var(--lu-ink-2);
  }

  .foot {
    display: flex;
    align-items: center;
    gap: var(--lu-space-2);
    margin-top: auto;
    padding-block: var(--lu-space-4);
    font-size: var(--lu-type-label);
  }

  .state {
    display: grid;
    place-items: center;
    width: var(--lu-target);
    font-size: var(--lu-type-lead);
    color: var(--lu-positive);
  }

  .state.update {
    color: var(--lu-accent-text);
  }
</style>
