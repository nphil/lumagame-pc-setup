import { ApiError, call } from './api.ts';
import { applyEvent, listen, type Link } from './events.ts';
import type { State, Topic } from './types.ts';

const EMPTY: State = { now: null, parts: null, games: null, changes: null, ideas: null, devices: null };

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
        this.data = next;
        this.heard = Date.now();
      },
      link: (to) => (this.link = to),
      later: (fn, ms) => {
        const t = setTimeout(fn, ms);
        return () => clearTimeout(t);
      },
    });
  };

  stop = () => this.#stop?.();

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
      if (opts.topic) this.data = { ...this.data, [opts.topic]: answer };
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

  update = async (ids: string[]) => {
    for (const id of ids) {
      if (!(await this.act(`part:${id}`, `/parts/${encodeURIComponent(id)}/update`, { topic: 'parts' }))) return;
    }
  };
}

export const store = new Store();
