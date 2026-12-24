import assert from 'node:assert/strict';
import { test } from 'node:test';
import { applyEvent, listen, RETRY_MS, type Link, type Source, type Wire } from '../src/lib/events.ts';
import type { State } from '../src/lib/types.ts';

const empty = (): State => ({ now: null, parts: null, games: null, changes: null, ideas: null, devices: null });

test('an event replaces its topic; an unknown or unreadable one changes nothing', () => {
  const s = empty();
  assert.equal(applyEvent(s, 'parts', '[{"id":"a"}]'), true);
  assert.equal(applyEvent(s, 'parts', '[{"id":'), false);
  assert.equal(applyEvent(s, 'parts', 'null'), false);
  assert.equal(applyEvent(s, 'secrets', '{}'), false);
  assert.deepEqual(s.parts, [{ id: 'a' }]);
});

function rig(why: 'ok' | 'out' | 'gone') {
  const sources: (Source & { fire(topic: string, data: string): void; closed: boolean })[] = [];
  const links: Link[] = [];
  const applied: string[] = [];
  const timers: { fn: () => void; ms: number }[] = [];
  const wire: Wire = {
    open: () => {
      const on = new Map<string, (e: { data: string }) => void>();
      const source = {
        onopen: null,
        onerror: null,
        readyState: 0,
        closed: false,
        addEventListener: (t: string, fn: (e: { data: string }) => void) => void on.set(t, fn),
        close() {
          this.closed = true;
        },
        fire: (t: string, data: string) => on.get(t)?.({ data }),
      };
      sources.push(source);
      return source;
    },
    probe: async () => why,
    apply: (topic) => applied.push(topic),
    link: (to) => links.push(to),
    later: (fn, ms) => {
      timers.push({ fn, ms });
      return () => {};
    },
  };
  const stop = listen(wire);
  const fail = async () => {
    await (sources.at(-1)!.onerror as unknown as () => Promise<void>)();
  };
  return { sources, links, applied, timers, stop, fail };
}

test('events reach the page and mark it live', () => {
  const r = rig('ok');
  r.sources[0].fire('now', '{}');
  assert.deepEqual(r.applied, ['now']);
  assert.equal(r.links.at(-1), 'live');
});

test('a device that was ended goes to the stranger page and stops asking', async () => {
  const r = rig('out');
  await r.fail();
  assert.equal(r.links.at(-1), 'stranger');
  assert.equal(r.sources[0].closed, true);
  assert.equal(r.timers.length, 0);
});

test('no answer is said, then the stream is opened again', async () => {
  const r = rig('gone');
  await r.fail();
  assert.equal(r.links.at(-1), 'offline');
  assert.equal(r.timers[0].ms, RETRY_MS);
  r.timers[0].fn();
  r.sources[1].fire('now', '{}');
  assert.equal(r.links.at(-1), 'live');
});

test('a short drop the browser mends itself is not shown', async () => {
  const r = rig('ok');
  await r.fail();
  assert.deepEqual(r.links, []);
  assert.equal(r.timers.length, 0);
});

test('nothing happens after stop', async () => {
  const r = rig('gone');
  const failing = r.fail();
  r.stop();
  await failing;
  assert.deepEqual(r.links, []);
});
