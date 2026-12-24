<script lang="ts">
  // A device that is not in yet: its own code, and it goes on by itself once someone allows it.
  import { onMount } from 'svelte';
  import { ApiError, call } from '../lib/api.ts';
  import { store } from '../lib/store.svelte.ts';
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';

  type Pairing = { id: string; code: string; until: number };
  let pairing = $state<Pairing | null>(null);
  let over = $state<'expired' | 'refused' | null>(null);
  let error = $state('');
  let asking = $state(false);
  let left = $state('');
  let timer: ReturnType<typeof setTimeout>;

  function deviceName(): string {
    const ua = navigator.userAgent;
    if (/iPhone/.test(ua)) return 'iPhone';
    if (/iPad/.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1)) return 'iPad';
    if (/Android/.test(ua)) return /Mobile/.test(ua) ? 'Android phone' : 'Android tablet';
    if (/Windows/.test(ua)) return 'Windows PC';
    if (/Macintosh/.test(ua)) return 'Mac';
    return 'Browser';
  }

  async function ask() {
    clearTimeout(timer);
    asking = true;
    error = '';
    over = null;
    try {
      pairing = await call<Pairing>('/pair', 'POST', { name: deviceName(), kind: 'browser' });
      tick();
    } catch (e) {
      error = (e as ApiError).message;
    }
    asking = false;
  }

  let ticks = 0;
  async function tick() {
    if (!pairing) return;
    const seconds = Math.max(0, Math.round((pairing.until - Date.now()) / 1000));
    left = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
    // Every other second is often enough to ask.
    if (ticks++ % 2 === 0) {
      try {
        const { state } = await call<{ state: string }>(`/pair/${encodeURIComponent(pairing.id)}`);
        error = '';
        if (state === 'allowed') {
          store.link = 'loading';
          store.start();
          return;
        }
        if (state === 'expired' || state === 'refused') {
          over = state;
          pairing = null;
          return;
        }
      } catch (e) {
        // The service started again and forgot who was waiting.
        if ((e as ApiError).status === 404) return ask();
        error = (e as ApiError).message;
      }
    }
    timer = setTimeout(tick, 1000);
  }

  onMount(() => {
    ask();
    return () => clearTimeout(timer);
  });
</script>

<main>
  <div class="box">
    <span class="mark"><Icon name="gamepad" />LumaGame PC</span>
    {#if pairing}
      <h1>Let this device in</h1>
      <p class="code num"><span class="sr">Your code is </span>{pairing.code}</p>
      <p>On your PC, open LumaGame, press the gear, and allow the device with this code.</p>
      <p class="quiet num">{error || `Waiting. The code is good for ${left}.`}</p>
    {:else if over}
      <h1>{over === 'refused' ? 'It was not allowed' : 'The code ran out'}</h1>
      <Button tone="go" big text="Get a new code" busy={asking} onclick={ask} />
    {:else if error}
      <h1>No code yet</h1>
      <p role="alert">{error}</p>
      <Button tone="go" big text="Try again" busy={asking} onclick={ask} />
    {:else}
      <h1>Asking for a code</h1>
      <p class="quiet">One moment.</p>
    {/if}
  </div>
</main>

<style>
  main {
    display: grid;
    place-items: center;
    min-height: 100dvh;
    padding: max(var(--lu-space-4), env(safe-area-inset-top)) var(--lu-space-4);
    background: radial-gradient(60rem 40rem at 50% 0%, var(--lu-glow-accent), transparent 70%);
  }

  .box {
    display: grid;
    justify-items: center;
    gap: var(--lu-space-5);
    width: min(32rem, 100%);
    text-align: center;
    font-size: var(--lu-type-lead);
    container-type: inline-size;
  }

  .mark {
    display: flex;
    align-items: center;
    gap: var(--lu-space-3);
    color: var(--lu-ink-2);
    font-size: var(--lu-type-body);
    font-weight: 750;
  }

  h1 {
    font-size: 2rem;
  }

  .code {
    font-size: var(--lu-type-code);
    font-weight: 800;
    letter-spacing: 0.02em;
    line-height: 1.1;
    white-space: nowrap;
  }

  .quiet {
    color: var(--lu-ink-2);
    font-size: var(--lu-type-label);
  }
</style>
