<script lang="ts">
  import { call } from '../lib/api.ts';
  import { bytes, resolution, short } from '../lib/format.ts';
  import { store } from '../lib/store.svelte.ts';
  import type { Action, Game, Shelf } from '../lib/types.ts';
  import { stepText } from '../lib/updates.ts';
  import Button from '../ui/Button.svelte';
  import Cover from '../ui/Cover.svelte';
  import Icon from '../ui/Icon.svelte';
  import type { IconName } from '../ui/icons.ts';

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

  let shelf = $state.raw<Shelf | null>(null);
  // Looked at often while a job runs, so that its bar moves.
  const working = $derived(shelf?.games.some((k) => k.job) ?? false);
  $effect(() => {
    const every = working ? 2000 : 15_000;
    let timer: number | undefined;
    let gone = false;
    const look = async () => {
      // One that fails keeps what was last said; the page tells of a PC that does not answer.
      const said = await call<Shelf>('/shelf').catch(() => null);
      if (gone) return;
      if (said) shelf = said;
      timer = window.setTimeout(look, every);
    };
    look();
    return () => {
      gone = true;
      clearTimeout(timer);
    };
  });
  const kept = $derived(shelf?.games.find((k) => k.id === game?.id));
  const drives = $derived(shelf?.drives.map((d) => `${d.id}: ${bytes(d.free)} free`).join(' · '));

  const WORDS: Record<Action, string> = { install: 'Install', update: 'Update', undo: 'Undo', check: 'Check', remove: 'Remove', stop: 'Stop' };
  // Removing takes a second tap.
  let sure = $state<string | null>(null);

  async function tend(id: string, action: Action) {
    if (action === 'remove' && sure !== id) {
      sure = id;
      return;
    }
    sure = null;
    const answer = await store.act(`shelf:${id}`, `/shelf/${encodeURIComponent(id)}/${action}`);
    if (answer) shelf = answer as Shelf;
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

    {#if kept}
      {const key = $derived(`shelf:${kept.id}`)}
      {const wrong = $derived(store.refused[key] ?? kept.failed)}
      {const job = $derived(kept.job)}
      <!-- Longshot is updated by its part below. -->
      {const actions = $derived(game.part ? [] : kept.can)}
      <div class="setting">
        <span class="words">
          <span class="name">{[kept.drive && `Drive ${kept.drive}:`, kept.bytes && bytes(kept.bytes)].filter(Boolean).join(' · ') || 'On the PC'}</span>
          <span class={['line num', { alert: wrong }]}>
            {#if job}
              {job.step}{job.percent === undefined ? '' : ` · ${job.percent}%`}
            {:else if wrong}
              {wrong}
            {:else if kept.newer}
              An update waits{kept.newer.bytes ? ` · ${bytes(kept.newer.bytes)}` : ''}
            {:else if actions.length && shelf?.busy}
              {shelf.busy}
            {:else}
              Up to date
            {/if}
          </span>
          {#if job?.percent !== undefined}
            <progress max="100" value={job.percent}></progress>
          {/if}
        </span>
        {#if store.mayChange && actions.length}
          <span class="actions">
            {#each actions as action (action)}
              <Button
                tone={action === 'update' ? 'soft' : action === 'remove' && sure === kept.id ? 'danger' : 'quiet'}
                text={action === 'remove' && sure === kept.id ? 'Remove?' : WORDS[action]}
                busy={key in store.busy}
                onclick={() => tend(kept.id, action)}
              />
            {/each}
          </span>
        {/if}
      </div>
    {/if}

    {#if game.ways.length > 1}
      <ul class="ways" aria-label="Ways to play">
        {#each game.ways as way (way.id)}
          <li>
            <span class="way-name"><Icon name={WAY_ICONS[way.id] ?? 'gauge'} />{way.name}</span>
            <span class="way-line">{way.line}</span>
          </li>
        {/each}
      </ul>
      <p class="choose">You choose on the TV.</p>
    {/if}

    {#if part}
      {const wrong = $derived(store.refused[`part:${part.id}`] ?? (part.progress ? null : part.failed))}
      <div class="setting">
        <span class="words">
          <span class="name">Update for {short(part)}</span>
          <span class={['line num', { alert: wrong }]}>{wrong ?? (part.progress ? stepText(part.progress) : `${part.installed} → ${part.newest}`)}</span>
        </span>
        {#if store.mayChange}
          <span class={{ away: part.progress }}>
            <Button tone="soft" icon="arrow-down" text="Update" busy={`part:${part.id}` in store.busy} onclick={() => store.update([part.id])} />
          </span>
        {/if}
      </div>
    {/if}

  </article>

  <h3>Your games</h3>
  {#if drives}<p class="drives num">{drives}</p>{/if}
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
  .away {
    visibility: hidden;
  }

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
    padding: 0;
    list-style: none;
  }

  .ways li {
    display: grid;
    align-content: start;
    gap: var(--lu-space-1);
    padding: var(--lu-space-3) min(var(--lu-space-4), 3vw);
    border-radius: var(--lu-radius-row);
    background: var(--lu-well);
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

  .choose {
    padding-block: var(--lu-space-2);
    color: var(--lu-ink-2);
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

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--lu-space-2);
  }

  progress {
    width: 100%;
    accent-color: var(--lu-ink);
  }

  .drives {
    padding: 0 var(--lu-inset-card) var(--lu-space-3);
    color: var(--lu-ink-2);
    font-size: var(--lu-type-label);
  }

  h3 {
    padding: var(--lu-space-6) var(--lu-inset-card) var(--lu-space-3);
  }

  h3 ~ ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 7rem), 1fr));
    gap: var(--lu-space-4) var(--lu-space-3);
    padding: 0 var(--lu-inset-card) var(--lu-space-3);
    list-style: none;
  }

  h3 ~ ul button {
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

  h3 ~ ul button[aria-pressed='true'] {
    color: var(--lu-ink);
  }

  h3 ~ ul button[aria-pressed='true'] .cover {
    border-color: var(--lu-edge-raised);
    box-shadow: var(--lu-shadow-raised);
    transform: translateY(-3px);
  }

  @media (hover: hover) {
    h3 ~ ul button:hover .cover {
      transform: translateY(-3px);
    }
  }

  .title {
    font-size: var(--lu-type-caption);
    font-weight: 600;
    line-height: 1.3;
  }
</style>
