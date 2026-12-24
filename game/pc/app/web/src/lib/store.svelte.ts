import { ApiError, call } from './api.ts';
import { applyEvent, listen, type Link } from './events.ts';
import type { Part, State, Topic } from './types.ts';
import { arrived, replacingItself, RESTART_MS } from './updates.ts';

const EMPTY: State = { now: null, parts: null, games: null, changes: null, ideas: null, devices: null };
/** How long a row says which version has arrived. */
const SAID_MS = 6000;

/** The page's one state: what the program said, and what is being asked of it. */
class Store {
  data = $state.raw<State>(EMPTY);
  link = $state<Link>('loading');
  /** When the last word came from the PC. */
  heard = $state(0);
  /** By action key: what is being asked (the chosen value, shown until the answer), */
  busy = $state<Record<string, unknown>>({});
  /** why it was refused, */
  refused = $state<Record<string, string>>({});
  /** and that it was just done. */
  done = $state<Record<string, boolean>>({});
  /** By part: the version that has just arrived, in words, for a moment. */
  said = $state<Record<string, string>>({});
  /** By part: the failure that was read in Updates. */
  seen = $state<Record<string, string>>({});
  /** The silence has lasted too long to be the PC app restarting. */
  #gaveUp = $state(false);
  #patience: number | undefined;
  /** The version each running update or undo began with, */
  #from = new Map<string, string>();
  /** and who waits for it to end. */
  #ended = new Map<string, () => void>();

  restarting = $derived(this.link === 'offline' && !this.#gaveUp && replacingItself(this.data.parts));

  me = $derived(this.data.devices?.in.find((d) => d.me) ?? null);
  // Until the devices are known the buttons are offered; the program refuses what may not be done.
  mayChange = $derived(this.me?.may.includes('change') ?? true);
  mayAdmin = $derived(this.me?.may.includes('admin') ?? false);

  #stop: (() => void) | null = null;

  start = () => {
    this.#stop?.();
    this.#stop = listen({
      open: () => new EventSource('/api/v1/events'),
      probe: () =>
        call('/now').then(
          () => 'ok' as const,
          (e: ApiError) => (e.status === 401 ? 'out' : 'gone'),
        ),
      apply: (topic, data) => {
        const next = { ...this.data };
        if (!applyEvent(next, topic, data)) return;
        this.#take(next);
        this.heard = Date.now();
      },
      link: (to) => {
        if (to === 'offline' && this.link !== 'offline') {
          this.#gaveUp = false;
          clearTimeout(this.#patience);
          this.#patience = window.setTimeout(() => (this.#gaveUp = true), RESTART_MS);
        }
        this.link = to;
      },
      later: (fn, ms) => {
        const t = setTimeout(fn, ms);
        return () => clearTimeout(t);
      },
    });
  };

  stop = () => this.#stop?.();

  /** Every new state comes through here, from the stream or from an answer. */
  #take(next: State) {
    const parts = next.parts;
    if (!parts || parts === this.data.parts) {
      this.data = next;
      return;
    }
    const news = arrived(this.#from, this.data.parts, parts);
    this.data = next;
    for (const [id, words] of Object.entries(news)) {
      this.said[id] = words;
      setTimeout(() => this.said[id] === words && delete this.said[id], SAID_MS);
    }
    for (const p of parts) {
      // A new run may fail with the same words again: they are news then.
      if (p.progress) {
        delete this.seen[p.id];
        delete this.said[p.id];
      } else {
        this.#ended.get(p.id)?.();
        this.#ended.delete(p.id);
      }
    }
  }

  /**
   * Asks the program to change something. The page shows the old value until it says yes.
   * `topic` is what the answer's body is.
   */
  async act(key: string, path: string, opts: { method?: string; body?: unknown; topic?: Topic; asked?: unknown } = {}): Promise<unknown> {
    if (key in this.busy) return null;
    this.busy[key] = opts.asked ?? true;
    delete this.refused[key];
    delete this.done[key];
    try {
      const answer = await call(path, opts.method ?? 'POST', opts.body);
      if (opts.topic) this.#take({ ...this.data, [opts.topic]: answer });
      this.done[key] = true;
      setTimeout(() => delete this.done[key], 1600);
      return answer;
    } catch (e) {
      const err = e as ApiError;
      this.refused[key] = err.message;
      if (err.status === 401) {
        this.stop();
        this.link = 'stranger';
      }
      return null;
    } finally {
      delete this.busy[key];
    }
  }

  /** Starts an update or takes the last one back; the answer already shows it under way. */
  run = (id: string, what: 'update' | 'undo', version?: string) =>
    this.act(`part:${id}`, `/parts/${encodeURIComponent(id)}/${what}`, { topic: 'parts', body: version ? { version } : undefined });

  /**
   * Updates to the versions the page shows at the press, one after the other: the next only when the one before is
   * done, and none after one that was refused or failed.
   */
  update = async (ids: string[]) => {
    const shown = ids.map((id) => this.data.parts?.find((p) => p.id === id)).filter((p): p is Part => Boolean(p?.newest));
    for (const { id, newest } of shown) {
      // One may have been put in by its own button meanwhile.
      if (this.data.parts?.find((p) => p.id === id)?.state !== 'update') continue;
      if (!(await this.run(id, 'update', newest!))) return;
      if (this.data.parts?.find((p) => p.id === id)?.progress) {
        const { promise, resolve } = Promise.withResolvers<void>();
        this.#ended.set(id, resolve);
        await promise;
      }
      if (this.data.parts?.find((p) => p.id === id)?.failed) return;
    }
  };
}

export const store = new Store();
