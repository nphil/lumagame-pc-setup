<script lang="ts">
  import { resolution, short } from '../lib/format.ts';
  import { store } from '../lib/store.svelte.ts';
  import type { Game } from '../lib/types.ts';
  import Button from '../ui/Button.svelte';
  import Cover from '../ui/Cover.svelte';
  import Icon from '../ui/Icon.svelte';
  import type { IconName } from '../ui/icons.ts';
  import Switch from '../ui/Switch.svelte';

  let picked = $state<string | null>(null);
  let broken = $state<Record<string, boolean>>({});

  const games = $derived(store.data.games);
  // The one being played, else the one last played, until another is chosen.
  const game = $derived(
    games?.find((g) => g.id === picked) ??
      games?.find((g) => g.id === store.data.now?.playing?.game) ??
      games?.toSorted((a, b) => (b.last_played ?? 0) - (a.last_played ?? 0))[0],
  );
  const part = $derived(store.data.parts?.find((p) => p.id === game?.part && p.state === 'update' && p.can.includes('update')));
  const chosen = $derived(game ? ((store.busy[`way:${game.id}`] as string | undefined) ?? game.way) : '');

  const WAY_ICONS: Record<string, IconName> = { '': 'sun', '120': 'zap', rt: 'sparkles' };

  function drawn(size: Game['size']): { icon: IconName; text: string } {
    if (size.state === 'right' && size.drawn)
      return { icon: 'circle-check', text: resolution(size.drawn) === '4K' ? 'Really drawn in 4K' : `Drawn at full size, ${resolution(size.drawn)}` };
    if (size.state === 'small' && size.drawn)
      return { icon: 'warning', text: `Drawn at ${resolution(size.drawn)}${size.wanted ? `, not ${resolution(size.wanted)}` : ''}` };
    if (size.state === 'small') return { icon: 'warning', text: 'Drawn smaller than the TV' };
    return { icon: 'clock', text: 'Not measured yet. Play it once.' };
  }

  const url = (path: string | undefined) => (path && !broken[path] ? path : undefined);
  function choose(way: string) {
    if (game && way !== chosen)
      store.act(`way:${game.id}`, `/games/${encodeURIComponent(game.id)}`, { method: 'PATCH', body: { way }, topic: 'games', asked: way });
  }
</script>

{#if !games}
  <p class="empty">Looking for your games.</p>
{:else if !game}
  <p class="empty">No games found on this PC yet.</p>
{:else}
  {const size = $derived(drawn(game.size))}
  <article aria-label={game.title}>
    <div class="art">
      {#if url(game.art.hero)}
        <img class="hero" src={game.art.hero} alt="" decoding="async" onerror={() => (broken[game.art.hero!] = true)} />
      {:else if url(game.art.portrait)}
        <img class="hero soft" src={game.art.portrait} alt="" decoding="async" onerror={() => (broken[game.art.portrait!] = true)} />
      {/if}
      <h2>
        {#if url(game.art.logo)}
          <img class="logo" src={game.art.logo} alt={game.title} onerror={() => (broken[game.art.logo!] = true)} />
        {:else}
          <span>{game.title}</span>
        {/if}
      </h2>
    </div>

    <p class="size {game.size.state}"><Icon name={size.icon} />{size.text}</p>

    {#if game.ways.length > 1}
      <div class="ways" role="radiogroup" aria-label="Way to play">
        {#each game.ways as way (way.id)}
          <button
            type="button"
            role="radio"
            aria-checked={chosen === way.id}
            aria-busy={store.busy[`way:${game.id}`] === way.id}
            disabled={!store.mayChange}
            onclick={() => choose(way.id)}
          >
            <span class="way-name"><Icon name={WAY_ICONS[way.id] ?? 'gauge'} />{way.name}</span>
            <span class="way-line">{way.line}</span>
          </button>
        {/each}
      </div>
      <p class="why" role="alert">{store.refused[`way:${game.id}`] ?? ''}</p>
    {/if}

    {#if part}
      <div class="setting">
        <span class="words">
          <span class="name">Update for {short(part)}</span>
          <span class={['line num', { alert: store.refused[`part:${part.id}`] }]}>{store.refused[`part:${part.id}`] ?? `${part.installed} → ${part.newest}`}</span>
        </span>
        {#if store.mayChange}
          <Button tone="soft" icon="arrow-down" text="Update" busy={`part:${part.id}` in store.busy} onclick={() => store.update([part.id])} />
        {/if}
      </div>
    {/if}

    {#each game.settings as setting (setting.key)}
      {const key = $derived(`setting:${game.id}:${setting.key}`)}
      <div class="setting">
        <span class="words">
          <span class="name">{setting.name}</span>
          {#if store.refused[key] ?? setting.note}
            <span class={['line', { alert: store.refused[key] }]} role={store.refused[key] ? 'alert' : undefined}>{store.refused[key] ?? setting.note}</span>
          {/if}
        </span>
        {#if setting.kind === 'switch'}
          <Switch
            label={setting.name}
            on={Boolean(store.busy[key] === undefined ? setting.value : store.busy[key] === 'on')}
            busy={key in store.busy}
            disabled={!store.mayChange}
            onchange={(on) =>
              store.act(key, `/games/${encodeURIComponent(game.id)}`, {
                method: 'PATCH',
                body: { settings: { [setting.key]: on } },
                topic: 'games',
                asked: on ? 'on' : 'off',
              })}
          />
        {:else}
          <span class="value">{String(setting.value)}</span>
        {/if}
      </div>
    {/each}
  </article>

  <h3>Your games</h3>
  <ul>
    {#each games as g (g.id)}
      <li>
        <button type="button" aria-pressed={g.id === game.id} onclick={() => (picked = g.id)}>
          <span class="cover"><Cover src={g.art.portrait} /></span>
          <span class="title">{g.title}</span>
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .empty {
    padding: var(--lu-space-7) var(--lu-inset-card);
    color: var(--lu-ink-2);
  }

  article {
    padding: var(--lu-space-2) var(--lu-inset-card) 0;
  }

  .art {
    position: relative;
    display: flex;
    align-items: flex-end;
    min-height: clamp(9rem, 30cqi, 14rem);
    overflow: hidden;
    border-radius: var(--lu-radius-card);
    background: var(--lu-well);
  }

  .hero {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .soft {
    object-position: 50% 45%;
  }

  h2 {
    position: relative;
    width: 100%;
    padding: var(--lu-space-6) var(--lu-space-4) var(--lu-space-3);
    font-size: var(--lu-type-lead);
  }

  .art:has(.hero) h2 {
    background: var(--lu-art-shade);
    color: var(--lu-art-ink);
  }

  .logo {
    max-width: min(60%, 16rem);
    max-height: 5.5rem;
  }

  .size {
    display: flex;
    align-items: center;
    gap: var(--lu-space-2);
    min-height: 3rem;
    font-weight: 650;
    color: var(--lu-ink-2);
  }

  .size.right :global(.icon) {
    color: var(--lu-positive);
  }

  .size.small {
    color: var(--lu-warning);
  }

  .ways {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 9.5rem), 1fr));
    gap: var(--lu-space-2);
  }

  .ways button {
    display: grid;
    align-content: start;
    gap: var(--lu-space-1);
    min-height: var(--lu-target);
    padding: var(--lu-space-3) min(var(--lu-space-4), 3vw);
    text-align: left;
    border-radius: var(--lu-radius-row);
    background: var(--lu-well);
    border: 1px solid transparent;
    transition:
      background-color var(--lu-motion-card) var(--lu-ease),
      box-shadow var(--lu-motion-focus) var(--lu-ease);
  }

  .ways button[aria-checked='true'] {
    background: var(--lu-raised);
    border-color: var(--lu-edge-raised);
    box-shadow: var(--lu-shadow-raised);
  }

  .ways button[aria-busy='true'] .way-name {
    color: var(--lu-accent-text);
  }

  .way-name {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 var(--lu-space-2);
    font-weight: 700;
  }

  .way-line {
    color: var(--lu-ink-2);
    font-size: var(--lu-type-caption);
  }

  [aria-checked='true'] .way-line {
    color: var(--lu-ink);
  }

  .why {
    min-height: 1.5rem;
    color: var(--lu-danger);
    font-size: var(--lu-type-label);
  }

  .setting {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--lu-space-2) var(--lu-space-4);
    min-height: 4rem;
    padding-block: var(--lu-space-2);
    border-top: 1px solid var(--lu-line);
  }

  .words {
    display: grid;
    flex: 1 1 10rem;
  }

  .name {
    font-weight: 650;
  }

  .line {
    color: var(--lu-ink-2);
    font-size: var(--lu-type-label);
  }

  .alert {
    color: var(--lu-danger);
  }

  h3 {
    padding: var(--lu-space-6) var(--lu-inset-card) var(--lu-space-3);
  }

  ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 7rem), 1fr));
    gap: var(--lu-space-4) var(--lu-space-3);
    padding: 0 var(--lu-inset-card) var(--lu-space-3);
    list-style: none;
  }

  ul button {
    display: grid;
    gap: var(--lu-space-2);
    width: 100%;
    text-align: left;
    border-radius: var(--lu-radius-row);
    color: var(--lu-ink-2);
  }

  .cover {
    display: block;
    aspect-ratio: 2 / 3;
    overflow: hidden;
    border-radius: var(--lu-radius-control);
    border: 1px solid var(--lu-edge);
    transition:
      transform var(--lu-motion-focus) var(--lu-ease),
      box-shadow var(--lu-motion-focus) var(--lu-ease);
  }

  ul button[aria-pressed='true'] {
    color: var(--lu-ink);
  }

  ul button[aria-pressed='true'] .cover {
    border-color: var(--lu-edge-raised);
    box-shadow: var(--lu-shadow-raised);
    transform: translateY(-3px);
  }

  @media (hover: hover) {
    ul button:hover .cover {
      transform: translateY(-3px);
    }
  }

  .title {
    font-size: var(--lu-type-caption);
    font-weight: 600;
    line-height: 1.3;
  }
</style>
