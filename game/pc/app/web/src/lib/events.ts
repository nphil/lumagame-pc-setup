import type { State, Topic } from './types.ts';

export const TOPICS: Topic[] = ['now', 'parts', 'games', 'changes', 'ideas', 'devices'];

/** One event replaces one topic. Anything unreadable leaves the last good data in place. */
export function applyEvent(state: State, topic: string, data: string): boolean {
  if (!(TOPICS as string[]).includes(topic)) return false;
  let body: unknown;
  try {
    body = JSON.parse(data);
  } catch {
    return false;
  }
  if (typeof body !== 'object' || body === null) return false;
  (state as Record<string, unknown>)[topic] = body;
  return true;
}

export type Link = 'loading' | 'live' | 'offline' | 'stranger';

export type Source = {
  addEventListener(type: string, fn: (e: { data: string }) => void): void;
  onopen: ((e: Event) => void) | null;
  onerror: ((e: Event) => void) | null;
  readyState: number;
  close(): void;
};

export type Wire = {
  open(): Source;
  /** Asks once why the stream broke: still in and reachable, no longer let in, or no answer at all. */
  probe(): Promise<'ok' | 'out' | 'gone'>;
  apply(topic: string, data: string): void;
  link(to: Link): void;
  later(fn: () => void, ms: number): () => void;
};

const CLOSED = 2;
export const RETRY_MS = 3000;

/** Keeps the page live. Returns how to stop. */
export function listen(wire: Wire): () => void {
  let source: Source | null = null;
  let cancel: (() => void) | null = null;
  let stopped = false;
  let asking = false;

  const close = () => {
    source?.close();
    source = null;
    cancel?.();
    cancel = null;
  };
  const start = () => {
    close();
    const s = wire.open();
    source = s;
    s.onopen = () => wire.link('live');
    for (const topic of TOPICS)
      s.addEventListener(topic, (e) => {
        wire.apply(topic, e.data);
        wire.link('live');
      });
    s.onerror = async () => {
      if (asking || source !== s) return;
      asking = true;
      const why = await wire.probe();
      asking = false;
      if (stopped || source !== s) return;
      if (why === 'out') {
        close();
        wire.link('stranger');
        return;
      }
      if (why === 'gone') wire.link('offline');
      // The browser retries a dropped stream by itself, but gives up for good on a refused one.
      if (why === 'gone' || s.readyState === CLOSED) {
        cancel?.();
        cancel = wire.later(start, RETRY_MS);
      }
    };
  };
  start();
  return () => {
    stopped = true;
    close();
  };
}
