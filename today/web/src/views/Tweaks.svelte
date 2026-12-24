<script lang="ts">
  import { store } from '../lib/store.svelte.ts';
  import type { Part } from '../lib/types.ts';
  import Icon from '../ui/Icon.svelte';
  import { partIcon } from '../ui/icons.ts';
  import Row from '../ui/Row.svelte';
  import Switch from '../ui/Switch.svelte';
  import ChangeLine from './ChangeLine.svelte';

  const switchable = (p: Part) => p.can.includes('on') || p.can.includes('off');
  const rows = $derived((store.data.parts ?? []).filter((p) => p.kind === 'setting' || switchable(p)));

  /** What the newest change to it brought: its reason to stay on. */
  const brought = (p: Part) => store.data.changes?.filter((c) => c.what.startsWith(p.name) && c.brought).sort((a, b) => b.at - a.at)[0]?.brought;
</script>

{#if !store.data.parts}
  <p class="quiet">Reading the settings.</p>
{:else}
  {#if rows.length}
    <ul>
      {#each rows as p (p.id)}
        {const key = $derived(`part:${p.id}`)}
        {const gain = $derived(brought(p))}
        <Row title={p.name} line={store.refused[key] ?? `${p.what}${p.installed && p.kind === 'setting' ? ` · ${p.installed.replaceAll(' ', '\u00a0')}` : ''}`} alert={Boolean(store.refused[key])}>
          {#snippet tile()}<Icon name={partIcon(p.id, p.kind)} />{/snippet}
          {#snippet extra()}
            {#if gain}<span class="gain"><Icon name="sparkles" />{gain}</span>{/if}
          {/snippet}
          {#snippet end()}
            {#if switchable(p)}
              <Switch
                label={p.name}
                on={store.busy[key] === undefined ? p.state !== 'off' : store.busy[key] === 'on'}
                busy={key in store.busy}
                disabled={!store.mayChange || !p.can.includes(p.state === 'off' ? 'on' : 'off')}
                onchange={(on) => store.act(key, `/parts/${encodeURIComponent(p.id)}/${on ? 'on' : 'off'}`, { topic: 'parts', asked: on ? 'on' : 'off' })}
              />
            {/if}
          {/snippet}
        </Row>
      {/each}
    </ul>
  {:else}
    <p class="quiet">Nothing to switch yet.</p>
  {/if}
  <ChangeLine />
{/if}

<style>
  ul {
    border-top: 1px solid var(--lu-line);
  }

  .quiet {
    padding: var(--lu-space-7) var(--lu-inset-card);
    color: var(--lu-ink-2);
  }

  .gain {
    display: flex;
    align-items: center;
    gap: var(--lu-space-2);
    color: var(--lu-accent-text);
    font-size: var(--lu-type-label);
  }
</style>
