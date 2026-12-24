<script lang="ts">
  import type { Snippet } from 'svelte';

  type Props = { title: string; line: string; alert?: boolean; hot?: boolean; tile: Snippet; extra?: Snippet; end?: Snippet };
  let { title, line, alert = false, hot = false, tile, extra, end }: Props = $props();
</script>

<li class={{ hot }}>
  <span class="tile">{@render tile()}</span>
  <span class="words">
    <span class="title">{title}</span>
    <!-- A refusal takes the line's place, so the row does not grow or move. -->
    <span class={['line num', { alert }]} role={alert ? 'alert' : undefined}>{line}</span>
    {#if extra}{@render extra()}{/if}
  </span>
  {#if end}<span class="end">{@render end()}</span>{/if}
</li>

<style>
  li {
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

  .title {
    font-size: var(--lu-type-title);
    font-weight: 650;
    line-height: 1.3;
  }

  .line {
    color: var(--lu-ink-2);
    font-size: var(--lu-type-label);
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
</style>
