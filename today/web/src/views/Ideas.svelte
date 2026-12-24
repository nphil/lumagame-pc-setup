<script lang="ts">
  import { when } from '../lib/format.ts';
  import { store } from '../lib/store.svelte.ts';
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';

  const ideas = $derived((store.data.ideas ?? []).filter((i) => i.state !== 'dismissed'));
  const answer = (id: string, what: 'accept' | 'dismiss') =>
    store.act(`idea:${id}`, `/ideas/${encodeURIComponent(id)}/${what}`, { topic: 'ideas', asked: what });
  // Only a web address is ever linked.
  const link = (source: string | null | undefined) => (source && /^https?:\/\//.test(source) ? source : null);
</script>

{#if !store.data.ideas}
  <p class="quiet">Fetching ideas.</p>
{:else if !ideas.length}
  <p class="quiet">No new ideas right now.</p>
{:else}
  <ul>
    {#each ideas as idea (idea.id)}
      {const key = $derived(`idea:${idea.id}`)}
      {const source = $derived(link(idea.source))}
      <li>
        <h3>{idea.title}</h3>
        <p>{idea.text}</p>
        <dl>
          <div class="gain">
            <dt><Icon name="plus" /><span class="sr">What you get</span></dt>
            <dd>{idea.gain}</dd>
          </div>
          <div>
            <dt><Icon name="clock" /><span class="sr">What it costs</span></dt>
            <dd>{idea.cost}</dd>
          </div>
          {#if idea.advice === 'wait'}
            <div class="wait">
              <dt><Icon name="warning" /><span class="sr">Advice</span></dt>
              <dd>Better to wait for now</dd>
            </div>
          {/if}
        </dl>
        <p class="meta">
          {idea.by} · {when(idea.at)}
          {#if source}
            <a href={source} target="_blank" rel="noreferrer">Source<Icon name="external-link" /></a>
          {/if}
        </p>
        <div class="choice">
          {#if idea.state === 'accepted'}
            <span class="taken"><Icon name="circle-check" />Accepted</span>
          {:else if store.mayChange}
            <Button
              tone={idea.advice === 'do' ? 'soft' : 'quiet'}
              text="Do it"
              label="Do it: {idea.title}"
              busy={store.busy[key] === 'accept'}
              disabled={key in store.busy}
              onclick={() => answer(idea.id, 'accept')}
            />
            <Button
              text="Not now"
              label="Not now: {idea.title}"
              busy={store.busy[key] === 'dismiss'}
              disabled={key in store.busy}
              onclick={() => answer(idea.id, 'dismiss')}
            />
          {/if}
          <span class="why" role="alert">{store.refused[key] ?? ''}</span>
        </div>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .quiet {
    padding: var(--lu-space-7) var(--lu-inset-card);
    color: var(--lu-ink-2);
  }

  ul {
    display: grid;
    gap: var(--lu-space-3);
    padding: var(--lu-space-2) var(--lu-space-3);
    list-style: none;
  }

  li {
    display: grid;
    gap: var(--lu-space-3);
    padding: var(--lu-inset-card);
    border-radius: var(--lu-radius-card);
    background: var(--lu-well);
  }

  dl {
    display: grid;
    gap: var(--lu-space-2);
    font-weight: 600;
  }

  dl div {
    display: flex;
    gap: var(--lu-space-3);
    align-items: center;
  }

  .gain dt {
    color: var(--lu-positive);
  }

  .wait {
    color: var(--lu-warning);
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--lu-space-2) var(--lu-space-4);
    color: var(--lu-ink-2);
    font-size: var(--lu-type-caption);
  }

  a {
    display: inline-flex;
    align-items: center;
    gap: var(--lu-space-1);
    min-height: var(--lu-target);
    min-width: var(--lu-target);
    border-radius: var(--lu-radius-pill);
    font-weight: 700;
  }

  .choice {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--lu-space-2);
    min-height: var(--lu-target);
  }

  .taken {
    display: flex;
    align-items: center;
    gap: var(--lu-space-2);
    color: var(--lu-positive);
    font-weight: 700;
  }

  .why {
    color: var(--lu-danger);
    font-size: var(--lu-type-label);
  }
</style>
