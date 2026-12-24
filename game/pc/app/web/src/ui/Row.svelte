<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { Part } from '../lib/types.ts';

  type Props = {
    title: string;
    line: string;
    alert?: boolean;
    hot?: boolean;
    /** A row that goes through an update: it keeps room for two lines, and for `ghost`, whatever it says. */
    steady?: boolean;
    ghost?: string;
    progress?: Part['progress'];
    /** Called once the row has been looked at. */
    onseen?: (() => void) | null;
    tile: Snippet;
    extra?: Snippet;
    end?: Snippet;
  };
  let { title, line, alert = false, hot = false, steady = false, ghost, progress = null, onseen = null, tile, extra, end }: Props = $props();

  function watch(seen: () => void) {
    return (row: Element) => {
      const eye = new IntersectionObserver(([entry]) => entry.isIntersecting && seen(), { threshold: 0.6 });
      eye.observe(row);
      return () => eye.disconnect();
    };
  }
</script>

<li class={{ hot, steady }} {@attach onseen && watch(onseen)}>
  <span class="tile">{@render tile()}</span>
  <span class="words">
    <span class="title">{title}</span>
    <!-- Whatever takes the line's place (a step, a refusal), the row does not grow or move. -->
    <span class="says">
      {#if ghost}<span class="line num ghost" aria-hidden="true">{ghost}</span>{/if}
      <span class={['line num', { alert }]} role={alert ? 'alert' : undefined}>{line}</span>
    </span>
    {#if extra}{@render extra()}{/if}
  </span>
  {#if end}<span class="end">{@render end()}</span>{/if}
  {#if progress}
    <span
      class="bar"
      role="progressbar"
      aria-label="{title}: {progress.step}"
      aria-valuemin="0"
      aria-valuemax="100"
      aria-valuenow={progress.percent ?? undefined}
    >
      <span class={['fill', { unknown: progress.percent == null }]} style:--share={(progress.percent ?? 0) / 100}></span>
    </span>
  {/if}
</li>

<style>
  li {
    position: relative;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--lu-space-3) var(--lu-space-5);
    min-height: 5.125rem;
    padding: var(--lu-space-3) var(--lu-inset-card);
    list-style: none;
    border-bottom: 1px solid var(--lu-line);
  }

  .hot {
    background: var(--lu-hot);
  }

  .steady {
    padding-block: var(--lu-space-2);
  }

  .tile {
    display: grid;
    place-items: center;
    width: 3.375rem;
    height: 3.375rem;
    flex: none;
    overflow: hidden;
    border-radius: var(--lu-radius-control);
    background: var(--lu-well);
    font-size: var(--lu-type-title);
  }

  .words {
    display: grid;
    flex: 1 1 8rem;
    min-width: 0;
  }

  /* The title and two lines, so that a longer sentence has its place before it comes. */
  .steady .words {
    align-content: center;
    min-height: calc(1.3 * var(--lu-type-title) + 2.9 * var(--lu-type-label));
  }

  .title {
    font-size: var(--lu-type-title);
    font-weight: 650;
    line-height: 1.3;
  }

  .says {
    display: grid;
  }

  .says > * {
    grid-area: 1 / 1;
  }

  .line {
    color: var(--lu-ink-2);
    font-size: var(--lu-type-label);
  }

  .ghost {
    visibility: hidden;
  }

  .alert {
    color: var(--lu-danger);
  }

  .end {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--lu-space-2);
    margin-left: auto;
  }

  .bar {
    position: absolute;
    inset: auto 0 -1px;
    height: 3px;
    overflow: clip;
    background: var(--lu-well);
  }

  .fill {
    display: block;
    height: 100%;
    background: var(--lu-accent-fill);
    transform: scaleX(var(--share));
    transform-origin: left;
    transition: transform var(--lu-motion-progress) linear;
  }

  /* No share known: a piece that travels. */
  .unknown {
    width: 35%;
    transform: none;
    animation: travel var(--lu-pulse) var(--lu-ease) infinite;
  }

  @keyframes travel {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(290%);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .unknown {
      width: 100%;
      opacity: 0.5;
      animation: none;
    }
  }
</style>
