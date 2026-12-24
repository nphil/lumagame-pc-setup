<script lang="ts">
  import { updatable } from '../lib/headline.ts';
  import { store } from '../lib/store.svelte.ts';
  import type { Part } from '../lib/types.ts';
  import { running, stepText } from '../lib/updates.ts';
  import Button from '../ui/Button.svelte';
  import Cover from '../ui/Cover.svelte';
  import Icon from '../ui/Icon.svelte';
  import { partIcon } from '../ui/icons.ts';
  import Row from '../ui/Row.svelte';

  // What is waiting comes first. The order is settled when the list opens: a row must not wander off when it is done.
  let order: string[] = [];
  const rows = $derived.by(() => {
    const parts = store.data.parts ?? [];
    if (!order.length) {
      const first = new Set([...parts.filter((p) => p.progress), ...updatable(parts)]);
      order = [...first, ...parts.filter((p) => !first.has(p))].map((p) => p.id);
    }
    // One that turned up later goes to the end.
    const place = new Map(order.map((id, i) => [id, i]));
    return parts.toSorted((a, b) => (place.get(a.id) ?? order.length) - (place.get(b.id) ?? order.length));
  });
  // One update or undo at a time.
  const occupied = $derived(Boolean(running(store.data.parts)));

  const art = (p: Part) => (p.kind === 'game' ? store.data.games?.find((g) => g.part === p.id)?.art.portrait : undefined);
  const about = (p: Part) => (p.minutes ? ` · about ${p.minutes} min` : '');
  const goesThroughUpdates = (p: Part) => Boolean(p.progress || p.failed || p.can.includes('update'));

  function line(p: Part): string {
    const refused = store.refused[`part:${p.id}`];
    if (refused) return refused;
    if (p.progress) return stepText(p.progress);
    if (p.failed) return p.failed;
    if (store.said[p.id]) return store.said[p.id];
    if (p.state === 'update' && p.newest) return `${p.installed ?? ''} → ${p.newest}${about(p)}`;
    if (p.state === 'off') return 'Off';
    return p.installed ?? p.what;
  }
  /** As long as the line that offers an update, which is what the row says before and after one. */
  const room = (p: Part) => (goesThroughUpdates(p) && p.installed ? `${p.installed} → ${p.newest ?? p.installed}${about(p)}` : undefined);
  const turnOn = (p: Part) => store.act(`part:${p.id}`, `/parts/${encodeURIComponent(p.id)}/on`, { topic: 'parts' });
</script>

{#snippet buttons(p: Part)}
  {const key = $derived(`part:${p.id}`)}
  {#if store.mayChange && p.can.includes('undo')}
    <Button icon="undo" label="Undo {p.name}" busy={key in store.busy} disabled={occupied} onclick={() => store.run(p.id, 'undo')} />
  {/if}
  {#if p.state === 'update' && p.can.includes('update') && store.mayChange}
    <Button
      tone={p.kind === 'driver' || p.kind === 'firmware' ? 'quiet' : 'soft'}
      text={p.failed ? 'Try again' : 'Update'}
      label="{p.failed ? 'Try again:' : 'Update'} {p.name}"
      busy={key in store.busy}
      disabled={occupied}
      onclick={() => store.update([p.id])}
    />
  {:else if p.state === 'off' && p.can.includes('on') && store.mayChange}
    <Button text="Turn on" label="Turn on {p.name}" busy={key in store.busy} onclick={() => turnOn(p)} />
  {:else}
    <span class={['state', p.state, { new: store.said[p.id] }]}>
      {#if p.state === 'ok'}<Icon name="circle-check" /><span class="sr">Up to date</span>
      {:else if p.state === 'update'}<Icon name="arrow-down" /><span class="sr">Update ready</span>{/if}
    </span>
  {/if}
{/snippet}

{#if !store.data.parts}
  <p class="quiet">Checking what is installed.</p>
{:else}
  <ul>
    {#each rows as p (p.id)}
      {const steady = $derived(goesThroughUpdates(p))}
      <Row
        title={p.name}
        line={line(p)}
        alert={Boolean(store.refused[`part:${p.id}`] || (p.failed && !p.progress))}
        hot={p.state === 'update'}
        {steady}
        ghost={room(p)}
        progress={p.progress}
        onseen={p.failed && !p.progress && store.seen[p.id] !== p.failed ? () => (store.seen[p.id] = p.failed!) : null}
      >
        {#snippet tile()}
          {#if art(p)}<Cover src={art(p)} />{:else}<Icon name={partIcon(p.id, p.kind)} />{/if}
        {/snippet}
        {#snippet end()}
          {#if steady && store.mayChange}
            <!-- The widest the buttons get is held, so nothing beside them moves from one state to the next. -->
            <span class="hold">
              <span class="acts room" aria-hidden="true" inert>
                {#if p.state === 'update' && p.can.includes('undo')}<Button icon="undo" label="Undo" />{/if}
                <Button text="Try again" />
              </span>
              <span class={['acts', { away: p.progress }]}>{@render buttons(p)}</span>
            </span>
          {:else}
            {@render buttons(p)}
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

  .hold {
    display: grid;
  }

  .acts {
    grid-area: 1 / 1;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--lu-space-2);
  }

  .room,
  .away {
    visibility: hidden;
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

  .new :global(.icon) {
    animation: arrive var(--lu-motion-spring) var(--lu-ease);
  }

  @keyframes arrive {
    from {
      transform: scale(0.4);
      opacity: 0;
    }
  }
</style>
