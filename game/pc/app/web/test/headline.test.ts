import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { facts, headline } from '../src/lib/headline.ts';
import type { Part, State } from '../src/lib/types.ts';

const read = (name: string) => JSON.parse(readFileSync(new URL(`../fixtures/${name}.json`, import.meta.url), 'utf8'));
const fixtures = (): State => ({
  now: read('now'),
  parts: read('parts'),
  games: read('games'),
  changes: read('changes'),
  ideas: read('ideas'),
  devices: read('devices'),
});
/** Nothing running, nobody asking: the fixtures' one update is what is left to say. */
const quiet = (): State => {
  const s = fixtures();
  s.now!.playing = null;
  s.devices!.asking = [];
  return s;
};
const ready = (p: Part): Part => ({ ...p, state: 'update', can: ['update'] });

test('a running game outranks a device asking and an update, and offers no button', () => {
  const h = headline(fixtures(), 'live');
  assert.equal(h.kind, 'playing');
  assert.equal(h.sub, 'Smooth on LumaGame TV');
  assert.equal(h.action, null);
});

test('a device asking outranks an update', () => {
  const s = fixtures();
  s.now!.playing = null;
  const h = headline(s, 'live');
  assert.equal(h.kind, 'asking');
  assert.equal(h.action?.do, 'devices');
});

test('one update names itself on the button', () => {
  const h = headline(quiet(), 'live');
  assert.equal(h.title, 'One update is ready');
  assert.deepEqual(h.action, { do: 'update', label: 'Update Zelda', ids: ['longshot'] });
});

test('several updates go together, but never with a driver or firmware', () => {
  const s = quiet();
  s.parts = s.parts!.map((p) => (p.id === 'stream' ? ready(p) : p));
  assert.deepEqual(headline(s, 'live').action, { do: 'update', label: 'Update all', ids: ['longshot', 'stream'] });
  s.parts = s.parts.map((p) => (p.id === 'driver' ? ready(p) : p));
  assert.equal(headline(s, 'live').title, 'Three updates are ready');
  assert.equal(headline(s, 'live').action?.do, 'tab');
});

test('an update the program cannot install is not offered', () => {
  const s = quiet();
  s.parts = s.parts!.map((p) => ({ ...p, can: [] }));
  assert.equal(headline(s, 'live').kind, 'well');
  assert.equal(headline(s, 'live').sub, 'Zelda 4.3.1 is out.');
  s.parts = s.parts.map((p) => ({ ...p, state: 'ok' }));
  assert.equal(headline(s, 'live').sub, 'Everything is up to date.');
});

test('no button for a device that may only look', () => {
  assert.equal(headline(quiet(), 'live', false).action, null);
});

test('no answer and asleep come before everything', () => {
  assert.equal(headline(fixtures(), 'offline').action?.do, 'retry');
  const s = fixtures();
  s.now!.pc.awake = false;
  assert.equal(headline(s, 'live').kind, 'asleep');
});

test('nothing is claimed before the PC has answered', () => {
  const s = quiet();
  s.parts = null;
  assert.equal(headline(s, 'live').kind, 'loading');
});

test('readings show only what was measured', () => {
  const s = quiet();
  s.now!.stream = null;
  s.now!.game = null;
  s.now!.card!.celsius = null;
  assert.deepEqual(
    facts(s.now).map((f) => f.value),
    ['95 %', '21 of 48 GB'],
  );
  assert.deepEqual(
    facts(fixtures().now).map((f) => f.value),
    ['68°', '60 fps', '4K HDR'],
  );
});
