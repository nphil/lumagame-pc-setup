// A small Chromium driver with no dependencies: serves web/dist with the mock (CSP included) and speaks DevTools.
import { spawn } from 'node:child_process';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { serve } from '../mock/server.mjs';

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

export async function start() {
  const server = await serve();
  const origin = `http://127.0.0.1:${server.address().port}`;
  const profile = await mkdtemp(join(tmpdir(), 'check-'));
  const chrome = spawn(
    process.env.CHROME ?? 'chromium',
    ['--headless=new', '--no-sandbox', '--disable-gpu', '--no-proxy-server', '--remote-debugging-port=0', `--user-data-dir=${profile}`, '--no-first-run', '--hide-scrollbars', 'about:blank'],
    { stdio: ['ignore', 'ignore', 'pipe'], env: { ...process.env, HOME: profile, XDG_CONFIG_HOME: profile, XDG_CACHE_HOME: profile } },
  );
  const endpoint = await new Promise((ok, fail) => {
    let log = '';
    chrome.stderr.on('data', (d) => {
      log += d;
      const m = log.match(/ws:\/\/\S+/);
      if (m) ok(m[0]);
    });
    setTimeout(() => fail(new Error(`Chromium did not start: ${log.slice(-300)}`)), 120000).unref();
  });
  const pages = await (await fetch(`${endpoint.replace('ws:', 'http:').replace(/\/devtools.*/, '')}/json`)).json();
  const ws = new WebSocket(pages.find((p) => p.type === 'page').webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  let id = 0;
  const waiting = new Map();
  const listeners = new Map();
  /** Page errors, CSP refusals and requests to anywhere else. */
  const errors = [];
  ws.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id) {
      waiting.get(m.id)?.(m.result ?? m);
      waiting.delete(m.id);
      return;
    }
    if (m.method === 'Runtime.exceptionThrown') errors.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
    if (m.method === 'Runtime.consoleAPICalled' && m.params.type === 'error') errors.push(m.params.args.map((a) => a.value ?? a.description).join(' '));
    if (m.method === 'Log.entryAdded' && m.params.entry.source === 'security') errors.push(m.params.entry.text);
    if (m.method === 'Network.requestWillBeSent' && !/^(data:|about:)/.test(m.params.request.url) && !m.params.request.url.startsWith(origin))
      errors.push(`request to ${m.params.request.url}`);
    listeners.get(m.method)?.(m.params);
  };
  const send = (method, params = {}) =>
    new Promise((r) => {
      waiting.set(++id, r);
      ws.send(JSON.stringify({ id, method, params }));
    });
  const js = async (expression) => (await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })).result?.value;
  await send('Page.enable');
  await send('Runtime.enable');
  await send('Log.enable');
  await send('Network.enable');
  const until = async (expression, what) => {
    for (let i = 0; i < 1200; i++) {
      if (await js(expression)) return;
      await sleep(25);
    }
    throw new Error(`Never happened: ${what} ${errors.at(-1) ?? ''}`);
  };
  return {
    origin,
    send,
    js,
    until,
    errors,
    on: (method, fn) => listeners.set(method, fn),
    async size(width, height, scale = 1, touch = false) {
      await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: scale, mobile: touch });
      await send('Emulation.setTouchEmulationEnabled', { enabled: touch, maxTouchPoints: 5 });
    },
    async media(features = {}) {
      await send('Emulation.setEmulatedMedia', { features: Object.entries(features).map(([name, value]) => ({ name, value })) });
    },
    /** A screen: the mock's state, the tab, the saved look, and what to tap once it is there. */
    async open({ mock = 'update', tab = '', then }, { theme, scheme = 'dark' } = {}) {
      await send('Page.navigate', { url: `${origin}/icon.svg` });
      await until(`location.pathname === '/icon.svg'`, 'blank');
      await send('Network.clearBrowserCookies');
      await js(`localStorage.setItem('lumagame.look', ${JSON.stringify(JSON.stringify({ mode: scheme, [scheme]: theme ?? `lucent-${scheme}` }))})`);
      await send('Page.navigate', { url: `${origin}/?mock=${mock}${tab ? `#${tab}` : ''}` });
      await until(`location.pathname === '/' && document.body?.dataset.ready === '1'`, `${mock} ${tab}`);
      await js('document.fonts.ready.then(() => true)');
      if (then) {
        await js(then);
        await sleep(600);
      }
    },
    async picture(format = 'webp', full = false) {
      const shot = await send('Page.captureScreenshot', { format, quality: 82, captureBeyondViewport: full });
      return Buffer.from(shot.data, 'base64');
    },
    async stop() {
      ws.close();
      server.close();
      server.closeAllConnections();
      chrome.kill();
      await sleep(200);
      await rm(profile, { recursive: true, force: true }).catch(() => {});
    },
  };
}
