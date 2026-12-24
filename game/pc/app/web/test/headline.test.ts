import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { facts, headline } from '../src/lib/headline.ts';
import type { Part, State } from '../src/lib/types.ts';
import { arrived, replacingItself } from '../src/lib/updates.ts';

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
  assert.equal(headline(quiet(), 'live', { mayUpdate: false }).action, null);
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

const change = (s: State, id: string, to: Partial<Part>): State => {
  s.parts = s.parts!.map((p) => (p.id === id ? { ...p, ...to } : p));
  return s;
};

test('a running update is the headline, with its step and share and no button', () => {
  const s = change(quiet(), 'longshot', { progress: { step: 'Building', percent: 43 } });
  const h = headline(s, 'live');
  assert.deepEqual([h.kind, h.title, h.sub, h.action], ['updating', 'Zelda is being updated', 'Building 43\u00a0%', null]);
  change(s, 'longshot', { progress: { step: 'Putting it in', percent: null } });
  assert.equal(headline(s, 'live').sub, 'Putting it in');
  // A game being played stays first.
  s.now!.playing = fixtures().now!.playing;
  assert.equal(headline(s, 'live').kind, 'playing');
});

test('a failed update is said under the headline until it was read', () => {
  const s = change(quiet(), 'longshot', { failed: 'The download broke off.' });
  const h = headline(s, 'live');
  assert.equal(h.title, 'One update is ready');
  assert.equal(h.trouble, 'Zelda: The download broke off.');
  assert.equal(headline(s, 'live', { seen: { longshot: 'The download broke off.' } }).trouble, '');
  // Another failure of the same part is news again.
  assert.notEqual(headline(s, 'live', { seen: { longshot: 'There is not enough free space on the PC.' } }).trouble, '');
});

test('the PC app replacing itself is not "no answer"', () => {
  const s = change(quiet(), 'lumagame', { progress: { step: 'Putting it in', percent: null } });
  assert.equal(replacingItself(s.parts), true);
  assert.equal(replacingItself(change(quiet(), 'longshot', { progress: { step: 'Building', percent: 1 } }).parts), false);
  assert.equal(headline(s, 'offline', { restarting: true }).title, 'Starting the new version');
  assert.equal(headline(s, 'offline').title, 'No answer from your PC');
});

test('a version is announced when its update or undo has come through, not otherwise', () => {
  const at = (over: Partial<Part>) => change(quiet(), 'longshot', over).parts!;
  const run = { step: 'Building', percent: 1 } as const;
  const from = new Map<string, string>();
  const before = at({});
  assert.deepEqual(arrived(from, null, before), {});
  const under = at({ progress: run });
  assert.deepEqual(arrived(from, before, under), {});
  // A restarting program shows the new version while it still says it is at work.
  const nearly = at({ installed: '4.3.1', progress: run });
  assert.deepEqual(arrived(from, under, nearly), {});
  const done = at({ installed: '4.3.1', state: 'ok', can: ['update', 'undo'] });
  assert.deepEqual(arrived(from, nearly, done), { longshot: '4.3.1 is in' });
  assert.deepEqual(arrived(from, done, done), {});
  // Undone before a single step was seen.
  assert.deepEqual(arrived(from, done, at({})), { longshot: '4.3.0 is back' });
  arrived(from, before, under);
  assert.deepEqual(arrived(from, under, at({ failed: 'The download broke off.' })), {});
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
