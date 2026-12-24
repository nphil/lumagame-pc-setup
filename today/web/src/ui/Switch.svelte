<script lang="ts">
  type Props = { on: boolean; label: string; busy?: boolean; disabled?: boolean; onchange: (on: boolean) => void };
  let { on, label, busy = false, disabled = false, onchange }: Props = $props();
</script>

<button type="button" role="switch" aria-checked={on} aria-label={label} aria-busy={busy} disabled={disabled || busy} onclick={() => onchange(!on)}>
  <span class="track"><span class="thumb"></span></span>
</button>

<style>
  button {
    display: grid;
    place-items: center;
    width: 4rem;
    min-height: var(--lu-target);
    flex: none;
    border-radius: var(--lu-radius-pill);
  }

  .track {
    width: 3.25rem;
    height: 2rem;
    padding: 0.25rem;
    border-radius: var(--lu-radius-pill);
    background: var(--lu-track-off);
    transition: background-color var(--lu-motion-card) var(--lu-ease);
  }

  .thumb {
    display: block;
    width: 1.5rem;
    height: 1.5rem;
    border-radius: var(--lu-radius-pill);
    background: var(--lu-ink);
    box-shadow: var(--lu-shadow-raised);
    transition: transform var(--lu-motion-spring) var(--lu-ease);
  }

  [aria-checked='true'] .track {
    background: var(--lu-accent-fill);
  }

  [aria-checked='true'] .thumb {
    background: var(--lu-accent-fill-ink);
    transform: translateX(1.25rem);
  }

  [aria-busy='true'] .thumb {
    animation: wait var(--lu-pulse) ease-in-out infinite alternate;
  }

  button:disabled:not([aria-busy='true']) {
    opacity: 0.5;
  }

  @keyframes wait {
    to {
      opacity: 0.35;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    [aria-busy='true'] .thumb {
      animation: none;
      opacity: 0.6;
    }
  }
</style>
