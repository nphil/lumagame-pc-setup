<script lang="ts">
  import Card from '../card/Card.svelte';
  import { facts, headline, type Action } from '../lib/headline.ts';
  import { store } from '../lib/store.svelte.ts';
  import { openPanel, showTab } from '../lib/ui.svelte.ts';
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';

  // While the PC app replaces itself the last readings stay: it is gone for seconds.
  const now = $derived(store.link === 'offline' && !store.restarting ? null : store.data.now);
  const say = $derived(headline(store.data, store.link, { mayUpdate: store.mayChange, restarting: store.restarting, seen: store.seen }));
  const readings = $derived(facts(now));
  const card = $derived(now?.card);

  // The figures that matter while a game runs: what is on screen, and how the card is doing.
  const playing = $derived.by(() => {
    if (say.kind !== 'playing' || !now) return null;
    const drawn = now.game?.fps;
    const shown = now.game?.shown ?? drawn;
    const figures: [string, string, string][] = [];
    if (shown != null) figures.push([String(Math.round(shown)), 'fps', 'on screen']);
    if (card?.celsius != null) figures.push([`${Math.round(card.celsius)}°`, '', 'card']);
    if (card) figures.push([String(card.busy), '%', 'busy']);
    const generated = drawn != null && shown != null && shown > drawn * 1.3;
    const note = generated
      ? `The game draws ${Math.round(drawn)}; frame generation makes it ${Math.round(shown)}.`
      : card?.watts != null
        ? `The card draws ${Math.round(card.watts)} W.`
        : '';
    return { figures, note };
  });

  const updating = $derived(say.action?.do === 'update' ? say.action.ids : []);
  const busy = $derived(updating.some((id) => `part:${id}` in store.busy));
  const refused = $derived(updating.map((id) => store.refused[`part:${id}`]).find(Boolean) ?? '');

  function run(action: Action) {
    if (action.do === 'update') store.update(action.ids);
    else if (action.do === 'devices') openPanel('devices');
    else if (action.do === 'retry') store.start();
    else showTab(action.tab);
  }
</script>

<section class="start" aria-label="Right now">
  <div class="card">
    <Card name={card?.name ?? 'NVIDIA GeForce RTX 3080'} celsius={card?.celsius ?? null} fan={card?.fan ?? null} />
  </div>

  <div class="say">
    <h1 class={{ long: say.title.length > 24 || say.kind === 'updating' }} aria-live="polite">{say.title}</h1>
    <p class="sub">{say.sub}</p>

    <!-- One place for the one button (or the figures of a running game): it keeps its height. -->
    <div class="slot">
      {#if playing}
        <dl class="figures num">
          {#each playing.figures as [value, unit, name] (name)}
            <div>
              <dt>{name}</dt>
              <dd>{value}{#if unit}<small>{unit}</small>{/if}</dd>
            </div>
          {/each}
        </dl>
      {:else if say.action}
        <Button
          tone="go"
          big
          icon={say.action.do === 'update' ? 'arrow-down' : say.action.do === 'devices' ? 'shield-check' : undefined}
          text={say.action.label}
          {busy}
          onclick={() => run(say.action!)}
        />
      {/if}
    </div>
    <p class="why" role="alert">{refused || say.trouble}</p>

    {#if playing}
      <p class="note num">{playing.note}</p>
    {:else}
      <ul class="facts num">
        {#each readings as fact (fact.icon)}
          <li title={fact.label}><Icon name={fact.icon} /><span class="sr">{fact.label}: </span>{fact.value}</li>
        {/each}
      </ul>
    {/if}
  </div>
</section>

<style>
  .start {
    display: grid;
    gap: var(--lu-space-5);
    min-width: 0;
  }

  /* One column: the card leaves room for the headline and the button on the first screen. */
  .card {
    width: min(100%, 30rem);
    justify-self: center;
  }

  .say {
    padding-inline: var(--lu-space-3);
    min-width: 0;
  }

  h1 {
    /* A smaller, long headline takes the same line as a short one. */
    min-height: calc(1.12 * var(--lu-type-display));
    font-size: var(--lu-type-display);
    letter-spacing: -0.025em;
  }

  h1.long {
    font-size: var(--lu-type-display-long);
  }

  .sub {
    margin-top: var(--lu-space-3);
    font-size: var(--lu-type-lead);
    color: var(--lu-ink-2);
  }

  .slot {
    display: flex;
    align-items: center;
    min-height: 3.625rem;
    margin-top: var(--lu-space-6);
  }

  .why {
    min-height: 1.5rem;
    margin-block: var(--lu-space-1);
    color: var(--lu-danger);
    font-size: var(--lu-type-label);
  }

  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--lu-space-2) 1.75rem;
    min-height: 1.75rem;
    list-style: none;
    font-weight: 600;
    font-size: var(--lu-type-lead);
    color: var(--lu-ink-2);
  }

  .facts li {
    display: flex;
    align-items: center;
    gap: var(--lu-space-2);
  }

  .figures {
    display: flex;
    flex-wrap: wrap;
    gap: var(--lu-space-2) var(--lu-space-7);
  }

  .figures div {
    display: flex;
    flex-direction: column-reverse;
  }

  dd {
    font-size: var(--lu-type-figure);
    font-weight: 700;
    letter-spacing: -0.03em;
    line-height: 1.05;
  }

  dd small {
    margin-left: 0.2em;
    font-size: 0.42em;
    color: var(--lu-ink-2);
    letter-spacing: 0;
  }

  dt {
    color: var(--lu-ink-2);
    font-size: var(--lu-type-label);
  }

  .note {
    min-height: 1.75rem;
    color: var(--lu-ink-2);
  }

  @container app (min-width: 56em) {
    .start {
      gap: 4.5rem;
      padding-top: 2.75rem;
      padding-bottom: var(--lu-space-7);
    }

    .card {
      width: min(100%, 38rem);
    }

    .card {
      width: min(calc(100% - var(--lu-space-4)), 41rem);
      margin-left: var(--lu-space-4);
      justify-self: start;
    }

    .say {
      padding-left: 4rem;
      padding-right: 0;
      max-width: 39rem;
    }
  }
</style>
