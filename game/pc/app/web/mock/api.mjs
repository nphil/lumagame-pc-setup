// Answers /api/v1 from fixtures/, for development and checks. `?mock=<scenario>` on the page picks a state
// and starts it fresh. ART=<dir> serves pictures for the games; without it the page shows its fallbacks.
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';

const FIXTURES = new URL('../fixtures/', import.meta.url);
const TOPICS = ['now', 'parts', 'games', 'changes', 'ideas', 'devices'];
const ART = {
  'thelegendofzeldaocarinaoftime-992f7518': { portrait: 'zelda-grid.png', hero: 'zelda-hero.png', logo: 'zelda-logo.png' },
  'steam:1954200': { portrait: '1954200.jpg' },
  'steam:526870': { portrait: '526870.jpg' },
};
const TIMES = new Set(['at', 'since', 'last_played', 'used', 'until', 'checked']);

async function fixtures() {
  const read = async (name) => JSON.parse(await readFile(new URL(`${name}.json`, FIXTURES), 'utf8'));
  const state = Object.fromEntries(await Promise.all(TOPICS.map(async (t) => [t, await read(t)])));
  // The fixtures' clock is moved to now, so "today" and "5 min ago" read true.
  const shift = Date.now() - state.now.at;
  const move = (v) => {
    if (Array.isArray(v)) v.forEach(move);
    else if (v && typeof v === 'object')
      for (const [k, x] of Object.entries(v)) {
        if (TIMES.has(k) && typeof x === 'number') v[k] = x + shift;
        else move(x);
      }
  };
  move(state);
  state.devices.asking.forEach((a) => (a.until = Date.now() + 300_000));
  return state;
}

/** The approved picture's moment: nothing runs, the TV is on, one update waits. */
function idle(s) {
  s.now.playing = null;
  s.now.game = null;
  Object.assign(s.now.stream, { fps: 60 });
  Object.assign(s.now.card, { celsius: 41, busy: 4, watts: 48, fan: 0 });
  s.devices.asking = [];
}

const part = (s, id) => s.parts.find((p) => p.id === id);
const done = (p) => Object.assign(p, { state: 'ok', installed: p.newest, can: ['undo'] });

const SCENARIOS = {
  playing: () => {},
  update: idle,
  asking: (s) => {
    const asking = s.devices.asking;
    idle(s);
    s.devices.asking = asking;
    done(part(s, 'longshot'));
  },
  well: (s) => {
    idle(s);
    done(part(s, 'longshot'));
  },
  many: (s) => {
    idle(s);
    Object.assign(part(s, 'stream'), { newest: '0.50.0', state: 'update', can: ['update'] });
    Object.assign(part(s, 'driver'), { newest: '622.10', state: 'update', can: ['update', 'undo'] });
  },
  asleep: (s) => {
    idle(s);
    Object.assign(s.now, { stream: null, card: null });
    s.now.pc.awake = false;
  },
  empty: (s) => {
    idle(s);
    Object.assign(s.now, { stream: null, card: null });
    Object.assign(s, { parts: [], games: [], changes: [], ideas: [] });
  },
  refuse: idle,
  slow: idle,
  noadmin: (s) => {
    idle(s);
    const me = s.devices.in.find((d) => d.me);
    me.may = ['read', 'change'];
    s.devices.in = [me];
  },
  offline: idle,
  gone: idle,
  stranger: idle,
  'stranger-go': idle,
};

const worlds = new Map();
async function world(name, fresh) {
  if (fresh || !worlds.has(name)) {
    const made = (async () => {
      const state = await fixtures();
      (SCENARIOS[name] ?? SCENARIOS.playing)(state);
      return { name, state, listeners: new Set(), polls: 0, hits: 0 };
    })();
    worlds.set(name, made);
  }
  return worlds.get(name);
}

const json = (res, body, status = 200) => {
  res.writeHead(status, { 'content-type': 'application/json', 'cache-control': 'no-store' });
  res.end(JSON.stringify(body));
};
const refuse = (res, status, error) => json(res, { error }, status);
const event = (topic, body) => `event: ${topic}\ndata: ${JSON.stringify(body)}\n\n`;

async function body(req) {
  let text = '';
  for await (const chunk of req) text += chunk;
  return text ? JSON.parse(text) : {};
}

function mutate(w, method, parts, input) {
  const s = w.state;
  const [top, id, verb] = parts;
  if (top === 'parts') {
    const p = part(s, id);
    if (!p) return [404, 'No such part.'];
    if (verb === 'update') done(p);
    else if (verb === 'undo') Object.assign(p, { newest: p.installed, installed: '610.88', state: 'update', can: ['update'] });
    else Object.assign(p, verb === 'on' ? { state: 'ok', can: ['off'] } : { state: 'off', can: ['on'] });
    return ['parts'];
  }
  if (top === 'games' && method === 'PATCH') {
    if (input.settings) return [409, 'This cannot be changed from here yet.'];
    s.games.find((g) => g.id === id).way = input.way;
    return ['games'];
  }
  if (top === 'ideas') {
    s.ideas.find((i) => i.id === id).state = verb === 'accept' ? 'accepted' : 'dismissed';
    return ['ideas'];
  }
  if (top === 'changes') {
    s.changes = s.changes.filter((c) => c.id !== id);
    return ['changes'];
  }
  if (top === 'devices') {
    if (verb === 'allow') {
      const a = s.devices.asking.find((x) => x.id === id);
      s.devices.in.push({ id: a.id, name: a.name, kind: 'browser', may: input.may ?? ['read', 'change'], since: Date.now(), used: Date.now(), me: false });
      s.devices.asking = s.devices.asking.filter((x) => x !== a);
    } else {
      s.devices.in = s.devices.in.filter((d) => d.id !== id);
      s.devices.asking = s.devices.asking.filter((d) => d.id !== id);
    }
    return ['devices'];
  }
  return [404, 'Nothing here.'];
}

export function api({ art = process.env.ART } = {}) {
  return async (req, res, next) => {
    const url = new URL(req.url, 'http://mock');
    const picked = url.searchParams.get('mock');
    if (!url.pathname.startsWith('/api/v1/')) {
      if (picked) {
        await world(picked, true);
        res.setHeader('set-cookie', `mock=${picked}; Path=/; SameSite=Strict`);
      }
      return next();
    }
    const w = await world(/(?:^|; )mock=([\w-]+)/.exec(req.headers.cookie ?? '')?.[1] ?? 'playing');
    const parts = url.pathname.slice('/api/v1/'.length).split('/').map(decodeURIComponent);

    if (parts[0] === 'games' && parts.length === 3 && req.method === 'GET') {
      const file = ART[Object.keys(ART).find((k) => parts[1].endsWith(k))]?.[parts[2]];
      const bytes = art && file ? await readFile(join(art, file)).catch(() => null) : null;
      if (!bytes) return refuse(res, 404, 'No picture.');
      res.writeHead(200, { 'content-type': file.endsWith('png') ? 'image/png' : 'image/jpeg' });
      return res.end(bytes);
    }
    if (w.name === 'offline' || (w.name === 'gone' && w.hits++ > 0)) return req.socket.destroy();

    if (parts[0] === 'pair') {
      if (req.method === 'POST') return json(res, { id: 'p1', code: '482 153', until: Date.now() + 300_000 });
      return json(res, { state: w.name === 'stranger-go' && ++w.polls >= 2 ? ((w.name = 'update'), 'allowed') : 'waiting' });
    }
    if (w.name.startsWith('stranger')) return refuse(res, 401, 'This device is not let in.');

    if (req.method === 'GET' && parts[0] === 'events') {
      res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-store' });
      for (const t of TOPICS) res.write(event(t, w.state[t]));
      if (w.name === 'gone') return setTimeout(() => res.end(), 500);
      w.listeners.add(res);
      return req.on('close', () => w.listeners.delete(res));
    }
    if (req.method === 'GET') return w.state[parts[0]] ? json(res, w.state[parts[0]]) : refuse(res, 404, 'Nothing here.');

    const input = await body(req);
    if (w.name === 'slow') await new Promise((r) => setTimeout(r, 4000));
    else await new Promise((r) => setTimeout(r, 250));
    if (w.name === 'refuse') return refuse(res, 409, 'A game is running. Try again when it is closed.');

    if (req.method === 'POST' && parts[0] === 'devices' && parts.length === 1) {
      const id = `d${w.state.devices.in.length + 1}`;
      w.state.devices.in.push({ id, name: input.name, kind: 'agent', may: input.may, since: Date.now(), used: Date.now(), me: false });
      for (const l of w.listeners) l.write(event('devices', w.state.devices));
      return json(res, { id, token: 'lg_3q7Vn2kP9sXcT4wYbH8mJdR6fAeZ1uQo' });
    }
    const [topic, message] = mutate(w, req.method, parts, input);
    if (typeof topic === 'number') return refuse(res, topic, message);
    for (const l of w.listeners) l.write(event(topic, w.state[topic]));
    json(res, w.state[topic]);
  };
}
