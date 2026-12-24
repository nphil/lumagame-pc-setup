<script lang="ts">
  import { ago, mayWords } from '../lib/format.ts';
  import { store } from '../lib/store.svelte.ts';
  import type { Device, May } from '../lib/types.ts';
  import Button from '../ui/Button.svelte';
  import Choice from '../ui/Choice.svelte';
  import Icon from '../ui/Icon.svelte';
  import type { IconName } from '../ui/icons.ts';

  const KINDS: Record<string, IconName> = { window: 'monitor', browser: 'smartphone', tv: 'tv', agent: 'bot' };
  const ACCESS = {
    read: ['read'],
    change: ['read', 'change'],
    admin: ['read', 'change', 'admin'],
  } satisfies Record<string, May[]>;
  const AGENT = { suggest: ['read', 'suggest'], change: ['read', 'change'] } satisfies Record<string, May[]>;

  let access = $state<Record<string, keyof typeof ACCESS>>({});
  let ending = $state<string | null>(null);
  let adding = $state(false);
  let name = $state('');
  let agentMay = $state<keyof typeof AGENT>('suggest');
  let token = $state<string | null>(null);
  let copied = $state(false);

  const devices = $derived(store.data.devices);
  const send = (key: string, path: string, method: string, body?: unknown) => store.act(key, path, { method, body, topic: 'devices' });
  const at = (d: Device) => `/devices/${encodeURIComponent(d.id)}`;

  async function make(e: SubmitEvent) {
    e.preventDefault();
    const answer = (await store.act('token', '/devices', { body: { name: name.trim(), may: AGENT[agentMay] } })) as { token: string } | null;
    if (answer) {
      token = answer.token;
      copied = false;
      adding = false;
      name = '';
    }
  }
  function copy() {
    navigator.clipboard.writeText(token!).then(
      () => (copied = true),
      () => (store.refused.token = 'Could not copy. Select it and copy by hand.'),
    );
  }
</script>

{#if !devices}
  <p class="quiet">Asking who is in.</p>
{:else}
  {#each devices.asking as a (a.id)}
    {const key = $derived(`pair:${a.id}`)}
    <section class="asking" aria-label="{a.name} asks to be let in">
      <h2>{a.name} asks to be let in</h2>
      <p class="code num">{a.code}</p>
      <p class="quiet">Allow it only if it shows the same code.</p>
      <Choice
        label="What {a.name} may do"
        options={[
          ['read', 'Look'],
          ['change', 'Change'],
          ['admin', 'Everything'],
        ]}
        value={access[a.id] ?? 'change'}
        onpick={(v) => (access[a.id] = v)}
      />
      <div class="pair">
        <Button
          tone="go"
          icon="check"
          text="Allow"
          busy={store.busy[key] === 'allow'}
          disabled={key in store.busy}
          onclick={() =>
            store.act(key, `/devices/${encodeURIComponent(a.id)}/allow`, {
              body: { may: ACCESS[access[a.id] ?? 'change'] },
              topic: 'devices',
              asked: 'allow',
            })}
        />
        <Button tone="danger" text="Refuse" busy={store.busy[key] === 'refuse'} disabled={key in store.busy} onclick={() => store.act(key, `/devices/${encodeURIComponent(a.id)}`, { method: 'DELETE', topic: 'devices', asked: 'refuse' })} />
      </div>
      <p class="why" role="alert">{store.refused[key] ?? ''}</p>
    </section>
  {/each}

  <h2>Who is in</h2>
  <ul>
    {#each devices.in as d (d.id)}
      {const key = $derived(`device:${d.id}`)}
      <li>
        <span class="tile"><Icon name={KINDS[d.kind] ?? 'globe'} /></span>
        <span class="words">
          <span class="name">{d.name}{#if d.me}<span class="me">This one</span>{/if}</span>
          <span class={['line', { alert: store.refused[key] }]} role={store.refused[key] ? 'alert' : undefined}>
            {store.refused[key] ?? (ending === d.id ? (d.me ? 'End this one? It will need a new code.' : 'End it? It loses access.') : `${mayWords(d.may)} · ${ago(d.used)}`)}
          </span>
        </span>
        {#if store.mayAdmin}
          <span class="end">
            {#if ending === d.id}
              <Button tone="danger" text="End" label="End {d.name}" busy={key in store.busy} onclick={() => send(key, at(d), 'DELETE')} />
              <Button text="Keep" onclick={() => (ending = null)} />
            {:else}
              <Button icon="x" label="End {d.name}" onclick={() => (ending = d.id)} />
            {/if}
          </span>
        {/if}
      </li>
    {/each}
  </ul>

  {#if !store.mayAdmin}
    <p class="quiet">To see others or let a device in, open this on your PC.</p>
  {:else if token}
    <section class="token" aria-label="The agent's token">
      <p>Shown only once. Give it to the agent now.</p>
      <code>{token}</code>
      <div class="pair">
        <Button tone="soft" icon={copied ? 'check' : 'copy'} text="Copy" onclick={copy} />
        <Button text="Done" onclick={() => (token = null)} />
      </div>
      <p class="why" role="alert">{store.refused.token ?? ''}</p>
    </section>
  {:else if adding}
    <form onsubmit={make}>
      <label>
        <span>Name of the agent</span>
        <input bind:value={name} required maxlength="60" autocomplete="off" />
      </label>
      <Choice
        label="What it may do"
        options={[
          ['suggest', 'Look and suggest'],
          ['change', 'Make changes'],
        ]}
        value={agentMay}
        onpick={(v) => (agentMay = v)}
      />
      <div class="pair">
        <button class="submit" type="submit" disabled={!name.trim() || 'token' in store.busy} aria-busy={'token' in store.busy}>Make its token</button>
        <Button text="Cancel" onclick={() => (adding = false)} />
      </div>
      <p class="why" role="alert">{store.refused.token ?? ''}</p>
    </form>
  {:else}
    <div class="add"><Button icon="plus" text="Add an agent" onclick={() => (adding = true)} /></div>
  {/if}
{/if}

<style>
  .quiet {
    color: var(--lu-ink-2);
    padding-block: var(--lu-space-2);
  }

  h2 {
    margin-block: var(--lu-space-2) var(--lu-space-3);
  }

  .asking,
  .token,
  form {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--lu-space-3);
    justify-items: start;
    padding: var(--lu-space-4) min(var(--lu-space-4), 4vw);
    margin-bottom: var(--lu-space-4);
    border-radius: var(--lu-radius-card);
    background: var(--lu-well);
  }

  .asking h2 {
    margin: 0;
  }

  .code {
    font-size: min(var(--lu-type-figure), 15cqi);
    font-weight: 800;
    letter-spacing: 0.04em;
    line-height: 1.1;
  }

  .pair {
    display: flex;
    flex-wrap: wrap;
    gap: var(--lu-space-2);
  }

  .why {
    color: var(--lu-danger);
    min-height: 1.25rem;
  }

  ul {
    list-style: none;
    margin-bottom: var(--lu-space-4);
  }

  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--lu-space-2) var(--lu-space-4);
    min-height: 4.5rem;
    padding-block: var(--lu-space-2);
    border-bottom: 1px solid var(--lu-line);
  }

  .tile {
    display: grid;
    place-items: center;
    width: 3rem;
    height: 3rem;
    border-radius: var(--lu-radius-control);
    background: var(--lu-well);
    font-size: var(--lu-type-title);
  }

  .words {
    display: grid;
    flex: 1 1 10rem;
    min-width: 0;
  }

  .name {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--lu-space-2);
    font-weight: 650;
  }

  .me {
    color: var(--lu-accent-text);
    font-size: var(--lu-type-caption);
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
    gap: var(--lu-space-1);
    margin-left: auto;
  }

  form {
    justify-items: stretch;
  }

  label {
    display: grid;
    gap: var(--lu-space-2);
    font-weight: 650;
  }

  input {
    min-height: var(--lu-target);
    min-width: 0;
    padding-inline: var(--lu-space-4);
    border: 1px solid var(--lu-edge);
    border-radius: var(--lu-radius-control);
    background: var(--lu-well);
    caret-color: var(--lu-accent);
  }

  code {
    max-width: 100%;
    padding: var(--lu-space-3);
    border-radius: var(--lu-radius-control);
    background: var(--lu-well);
    font-size: var(--lu-type-label);
    overflow-wrap: anywhere;
    -webkit-user-select: all;
    user-select: all;
  }

  .submit {
    min-height: var(--lu-target);
    padding-inline: var(--lu-space-5);
    border-radius: var(--lu-radius-pill);
    background: var(--lu-accent-fill);
    color: var(--lu-accent-fill-ink);
    font-weight: 700;
  }

  .submit:disabled {
    opacity: 0.5;
  }
</style>
