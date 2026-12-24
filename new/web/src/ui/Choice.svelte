<script lang="ts" generics="T extends string">
  // A few choices of one thing, side by side; the chosen one is raised.
  type Props = { label: string; options: readonly (readonly [T, string])[]; value: T; onpick: (value: T) => void };
  let { label, options, value, onpick }: Props = $props();
</script>

<div role="radiogroup" aria-label={label}>
  {#each options as [id, name] (id)}
    <button type="button" role="radio" aria-checked={value === id} onclick={() => onpick(id)}>{name}</button>
  {/each}
</div>

<style>
  div {
    display: flex;
    flex-wrap: wrap;
    gap: var(--lu-space-1);
    padding: var(--lu-space-1);
    border-radius: var(--lu-radius-row);
    background: var(--lu-well);
    max-width: 100%;
  }

  button {
    flex: 1 1 auto;
    min-height: 2.75rem;
    padding-inline: var(--lu-space-4);
    border-radius: var(--lu-radius-control);
    font-weight: 650;
    color: var(--lu-ink-2);
    transition:
      background-color var(--lu-motion-card) var(--lu-ease),
      color var(--lu-motion-label) linear;
  }

  button[aria-checked='true'] {
    background: var(--lu-raised);
    color: var(--lu-ink);
    box-shadow: var(--lu-shadow-raised);
  }
</style>
