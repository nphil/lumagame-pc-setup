<script lang="ts">
  import { closePanel, ui } from '../lib/ui.svelte.ts';
  import Button from '../ui/Button.svelte';
  import Choice from '../ui/Choice.svelte';
  import Devices from './Devices.svelte';
  import Look from './Look.svelte';

  let dialog: HTMLDialogElement;
  $effect(() => {
    if (ui.panel && !dialog.open) dialog.showModal();
    else if (!ui.panel && dialog.open) dialog.close();
  });
</script>

<!-- Back, Escape and a tap outside all close it. The keyboard already has Escape. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog
  bind:this={dialog}
  aria-label="Devices and look"
  oncancel={(e) => {
    e.preventDefault();
    closePanel();
  }}
  onclick={(e) => e.target === dialog && closePanel()}
>
  {#if ui.panel}
    <div class="inside">
      <div class="head">
        <Choice
          label="Show"
          options={[
            ['devices', 'Devices'],
            ['look', 'Look'],
          ]}
          value={ui.panel}
          onpick={(panel) => (ui.panel = panel)}
        />
        <Button icon="x" label="Close" onclick={closePanel} />
      </div>
      <div class="body">
        {#if ui.panel === 'devices'}
          <Devices />
        {:else}
          <Look />
        {/if}
      </div>
    </div>
  {/if}
</dialog>

<style>
  dialog {
    position: fixed;
    inset: 0;
    margin: auto;
    width: min(36rem, 100% - 1rem);
    max-width: none;
    height: fit-content;
    max-height: calc(100dvh - 1rem);
    border: 1px solid var(--lu-edge);
    border-radius: var(--lu-radius-sheet);
    color: var(--lu-ink);
    background: linear-gradient(var(--lu-glass), var(--lu-glass)), var(--lu-canvas);
    box-shadow: var(--lu-shadow-rest);
    overflow: hidden;
    overscroll-behavior: contain;
    transition:
      opacity var(--lu-motion-layer) var(--lu-ease),
      transform var(--lu-motion-layer) var(--lu-ease);
  }

  @starting-style {
    dialog[open] {
      opacity: 0;
      transform: translateY(1rem);
    }
  }

  dialog::backdrop {
    background: var(--lu-scrim);
  }

  .inside {
    display: flex;
    flex-direction: column;
    max-height: calc(100dvh - 1rem - 2px);
    container-type: inline-size;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--lu-space-3);
    padding: var(--lu-space-4) var(--lu-space-4) var(--lu-space-2);
  }

  .body {
    min-height: 0;
    overflow-y: auto;
    scrollbar-width: thin;
    padding: var(--lu-space-3) var(--lu-space-4) var(--lu-space-5);
  }
</style>
