<script lang="ts">
  import Icon from './Icon.svelte';
  import type { IconName } from './icons.ts';

  type Props = {
    /** go: the one bright button of a view. soft: a tinted choice. quiet: everything else. danger: ends something. */
    tone?: 'go' | 'soft' | 'quiet' | 'danger';
    icon?: IconName;
    text?: string;
    /** The spoken name when the face is only a glyph, or says too little alone. */
    label?: string;
    big?: boolean;
    busy?: boolean;
    done?: boolean;
    disabled?: boolean;
    onclick?: (e: MouseEvent) => void;
  };
  let { tone = 'quiet', icon, text, label, big = false, busy = false, done = false, disabled = false, onclick }: Props = $props();
</script>

<button type="button" class={['btn', tone, { big, glyph: !text }]} aria-label={label} aria-busy={busy} disabled={disabled || busy} {onclick}>
  <!-- The face keeps the button's size while the answer is out: nothing beside it moves. -->
  <span class={['face', { veiled: busy || done }]}>
    {#if icon}<Icon name={icon} />{/if}
    {#if text}<span>{text}</span>{/if}
  </span>
  {#if busy}
    <span class="over spin"><Icon name="loader" /></span>
  {:else if done}
    <span class="over"><Icon name="check" /></span>
  {/if}
</button>

<style>
  .btn {
    display: inline-grid;
    place-items: center;
    min-width: var(--lu-target);
    min-height: var(--lu-target);
    padding: 0.5em min(1.25em, 5vw);
    border-radius: var(--lu-radius-pill);
    font-weight: 700;
    font-size: var(--lu-type-label);
    line-height: 1.2;
    text-align: center;
    background: var(--lu-raised);
    flex: none;
    max-width: 100%;
    transition:
      box-shadow var(--lu-motion-press) var(--lu-ease-press),
      opacity var(--lu-motion-label) linear;
  }

  .btn > :global(*) {
    grid-area: 1 / 1;
  }

  .glyph {
    padding: 0;
    width: var(--lu-target);
    background: transparent;
    font-size: var(--lu-type-lead);
  }

  .big {
    min-height: 3.625rem;
    padding-inline: min(1.75rem, 6vw);
    font-size: var(--lu-type-title);
  }

  .go {
    background: var(--lu-accent-fill);
    color: var(--lu-accent-fill-ink);
    box-shadow: var(--lu-shadow-go);
  }

  .soft {
    background: var(--lu-hot);
    color: var(--lu-accent-text);
    background-image: linear-gradient(var(--lu-well), var(--lu-well));
  }

  .danger {
    color: var(--lu-danger);
  }

  @media (hover: hover) {
    .btn:not(:disabled):hover {
      box-shadow: inset 0 0 0 100vmax var(--lu-hover-wash);
    }
  }

  .btn:not(:disabled):active {
    box-shadow: inset 0 0 0 100vmax var(--lu-press-wash);
  }

  .btn:disabled:not([aria-busy='true']) {
    opacity: 0.5;
  }

  .face {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 0.5em;
  }

  .veiled {
    visibility: hidden;
  }

  .spin :global(svg) {
    animation: spin var(--lu-spin) linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(1turn);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spin :global(svg) {
      animation: none;
    }
  }
</style>
