<script lang="ts">
  // What changed, oldest to newest, on a line the finger drags along. Picking a stop shows what it brought.
  import { when } from '../lib/format.ts';
  import { store } from '../lib/store.svelte.ts';
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';

  const STOPS = 8;
  const all = $derived((store.data.changes ?? []).toSorted((a, b) => a.at - b.at));
  const line = $derived(all.slice(-STOPS));
  const last = $derived(line.length - 1);

  let pickedId = $state<string | null>(null);
  const at = $derived.by(() => {
    const i = line.findIndex((c) => c.id === pickedId);
    return i < 0 ? last : i;
  });
  const change = $derived(line[at]);

  /** Where the handle is while a finger holds it, in stops. */
  let held = $state<number | null>(null);
  const pos = $derived(held ?? at);
  const share = $derived(last > 0 ? pos / last : 1);

  let track = $state<HTMLDivElement>()!;
  let start: { x: number; y: number; id: number; dragging: boolean } | null = null;
  let trace: [number, number][] = [];

  const stopAt = (x: number) => {
    const box = track.getBoundingClientRect();
    return Math.min(last, Math.max(0, ((x - box.left) / box.width) * last));
  };
  const pick = (i: number) => (pickedId = line[Math.min(last, Math.max(0, i))]?.id ?? null);

  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    start = { x: e.clientX, y: e.clientY, id: e.pointerId, dragging: false };
    trace = [];
  }
  function move(e: PointerEvent) {
    if (!start || e.pointerId !== start.id) return;
    if (!start.dragging) {
      const dx = Math.abs(e.clientX - start.x);
      const dy = Math.abs(e.clientY - start.y);
      // The first 8 pixels say whether this is a drag along the line or a scroll of the page.
      if (Math.max(dx, dy) < 8) return;
      if (dy > dx) return void (start = null);
      start.dragging = true;
      track.setPointerCapture(e.pointerId);
    }
    held = stopAt(e.clientX);
    trace.push([e.timeStamp, held]);
    if (trace.length > 5) trace.shift();
    pick(Math.round(held));
  }
  function up(e: PointerEvent) {
    if (!start || e.pointerId !== start.id) return;
    if (!start.dragging) pick(Math.round(stopAt(e.clientX)));
    else if (held !== null) {
      // A flick carries on: the speed of the last moments, a tenth of a second ahead.
      const [first] = trace;
      const speed = first && e.timeStamp > first[0] ? (held - first[1]) / (e.timeStamp - first[0]) : 0;
      pick(Math.round(held + speed * 100));
    }
    held = null;
    start = null;
  }
  function cancel() {
    held = null;
    start = null;
  }
  function keys(e: KeyboardEvent) {
    const to = { ArrowLeft: at - 1, ArrowDown: at - 1, ArrowRight: at + 1, ArrowUp: at + 1, Home: 0, End: last }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    pick(to);
  }
</script>

<section aria-labelledby="changed">
  <h3 id="changed">What changed</h3>
  {#if !change}
    <p class="quiet">Nothing has changed yet.</p>
  {:else}
    {const key = $derived(`change:${change.id}`)}
    <!-- All changes lie in one cell, only the picked one showing: nothing below moves as the handle does. -->
    <div class="stack">
      {#each line as c, i (c.id)}
        <div class={['head', { ghost: i !== at }]} aria-hidden={i !== at}>
          <span class="words">
            <span class="when num">{when(c.at)}</span>
            <span class="what">{c.what}</span>
          </span>
          <span class="to num">{c.to}<span class="from">was {c.from}</span></span>
        </div>
      {/each}
    </div>

    <div class="line">
      <div
        class={['track', { held: held !== null }]}
        role="slider"
        tabindex="0"
        aria-label="Point in time"
        aria-valuemin="1"
        aria-valuemax={line.length}
        aria-valuenow={at + 1}
        aria-valuetext="{change.what}, {change.to}, {when(change.at)}"
        bind:this={track}
        onpointerdown={down}
        onpointermove={move}
        onpointerup={up}
        onpointercancel={cancel}
        onkeydown={keys}
      >
        <span class="rail"></span>
        <span class="fill" style:transform="scaleX({share})"></span>
        {#each line as c, i (c.id)}
          <span class={['stop', { past: i <= pos }]} style:left="{last ? (i / last) * 100 : 100}%"></span>
        {/each}
        <span class="slide" style:transform="translateX({share * 100}%)"><span class="handle"></span></span>
      </div>
    </div>

    <div class="detail">
      <div class="stack">
        {#each line as c, i (c.id)}
          <div class={['story', { ghost: i !== at }]} aria-hidden={i !== at}>
            {#if c.detail}<p>{c.detail}</p>{/if}
            {#if c.brought}<p class="gain"><Icon name="sparkles" />{c.brought}</p>{/if}
          </div>
        {/each}
      </div>
      <div class="foot">
        <span class={['by', { alert: store.refused[key] }]} role={store.refused[key] ? 'alert' : undefined}>{store.refused[key] ?? `By ${change.by}`}</span>
        {#if change.undo && store.mayChange}
          <Button
            icon="undo"
            text="Undo this"
            busy={key in store.busy}
            done={store.done[key]}
            onclick={() => store.act(key, `/changes/${encodeURIComponent(change.id)}/undo`, { topic: 'changes' })}
          />
        {:else}
          <span class="stays">Stays</span>
        {/if}
      </div>
    </div>
  {/if}
</section>

<style>
  section {
    padding: var(--lu-space-6) var(--lu-inset-card) var(--lu-space-3);
  }

  .quiet {
    padding-top: var(--lu-space-3);
    color: var(--lu-ink-2);
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: var(--lu-space-2) var(--lu-space-4);
    min-height: 5rem;
    padding-top: var(--lu-space-3);
  }

  .stack {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
  }

  .stack > * {
    grid-area: 1 / 1;
  }

  .ghost {
    visibility: hidden;
  }

  .story {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--lu-space-2);
    align-content: start;
  }

  .words {
    display: grid;
    flex: 1 1 12rem;
  }

  .when,
  .from {
    color: var(--lu-ink-2);
    font-size: var(--lu-type-caption);
  }

  .what {
    font-size: var(--lu-type-lead);
    font-weight: 700;
    line-height: 1.25;
  }

  .to {
    display: grid;
    justify-items: end;
    margin-left: auto;
    font-size: var(--lu-type-title);
    font-weight: 750;
    text-align: right;
  }

  .from {
    font-weight: 500;
  }

  /* The sliding layer is as wide as the line and moves along it: clipped, or it would widen the page. */
  .line {
    overflow-x: clip;
    padding: var(--lu-space-2) 0.875rem;
  }

  .track {
    position: relative;
    height: var(--lu-target);
    touch-action: pan-y;
    cursor: pointer;
    border-radius: var(--lu-radius-pill);
    -webkit-user-select: none;
    user-select: none;
  }

  .rail,
  .fill {
    position: absolute;
    inset: calc(50% - 2px) 0 auto;
    height: 4px;
    border-radius: var(--lu-radius-pill);
    background: var(--lu-track-off);
  }

  .fill {
    background: var(--lu-accent);
    transform-origin: left;
  }

  .stop {
    position: absolute;
    top: 50%;
    width: 0.625rem;
    height: 0.625rem;
    border-radius: var(--lu-radius-pill);
    background: var(--lu-ink-3);
    translate: -50% -50%;
  }

  .stop.past {
    background: var(--lu-accent);
  }

  .slide {
    position: absolute;
    inset: 0;
    pointer-events: none;
  }

  .handle {
    position: absolute;
    top: 50%;
    left: 0;
    width: 1.75rem;
    height: 1.75rem;
    border-radius: var(--lu-radius-pill);
    background: var(--lu-ink);
    box-shadow: var(--lu-shadow-raised);
    translate: -50% -50%;
  }

  .fill,
  .slide {
    transition: transform var(--lu-motion-spring) var(--lu-ease);
  }

  .held .fill,
  .held .slide {
    transition: none;
  }

  .detail {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--lu-space-2);
    align-content: start;
    min-height: 9rem;
    padding: var(--lu-space-4) min(var(--lu-space-4), 4vw);
    border-radius: var(--lu-radius-card);
    background: var(--lu-well);
  }

  .gain {
    display: flex;
    align-items: center;
    gap: var(--lu-space-2);
    color: var(--lu-accent-text);
    font-weight: 650;
  }

  .foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--lu-space-2) var(--lu-space-4);
    min-height: var(--lu-target);
  }

  .by,
  .stays {
    color: var(--lu-ink-2);
    font-size: var(--lu-type-label);
  }

  .alert {
    color: var(--lu-danger);
  }
</style>
