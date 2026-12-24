// What the page does when touched: the one button, refusals, tabs, panels, the draggable line, the fan, the stranger.
import { sleep, start } from './browser.mjs';

const b = await start();
let failed = 0;
let passed = 0;
const say = (ok, text) => {
  if (ok) passed++;
  else failed++;
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${text}`);
};
const q = (s) => `document.querySelector(${JSON.stringify(s)})`;
const text = (s) => b.js(`${q(s)}?.textContent.trim() ?? null`);
const places = () => b.js(`JSON.stringify(['h1', '.sub', '.slot', '.facts', '.tabs'].map((s) => { const r = document.querySelector(s).getBoundingClientRect(); return [Math.round(r.x), Math.round(r.y)]; }))`);
const key = async (k) => {
  for (const type of ['keyDown', 'keyUp'])
    await b.send('Input.dispatchKeyEvent', { type, key: k, code: k, windowsVirtualKeyCode: { Escape: 27, End: 35, Home: 36, ArrowLeft: 37, ArrowRight: 39 }[k] });
  await sleep(350);
};
const spinning = () =>
  b.js(`Promise.all(document.getAnimations().filter((a) => a.effect.target.classList.contains('rotor')).map((a) => a.ready)).then((all) => all.filter((a) => a.playState === 'running').map((a) => a.playbackRate))`);
const touch = (type, points) => b.send('Input.dispatchTouchEvent', { type, touchPoints: points });
async function swipe(x, y, dx, dy, ms = 160) {
  const n = Math.round(ms / 16);
  await touch('touchStart', [{ x, y }]);
  for (let i = 1; i <= n; i++) {
    await touch('touchMove', [{ x: x + (dx * i) / n, y: y + (dy * i) / n }]);
    await sleep(16);
  }
  await touch('touchEnd', []);
  await sleep(500);
}

await b.size(1440, 900);

// The one button: busy, then done, and nothing else moves.
await b.open({ mock: 'slow' });
let before = await places();
await b.js(`${q('.slot button')}.click()`);
await sleep(300);
say((await b.js(`${q('.slot button')}.getAttribute('aria-busy')`)) === 'true' && (await places()) === before, 'update is busy without moving anything');
await b.until(`${q('h1')}.textContent === 'All is well'`, 'all well');
say(!(await b.js(`!!${q('.slot button')}`)) && (await places()) === before, 'after the update the button goes and nothing moves');

// Refused: the reason beside it, the old value stays.
await b.open({ mock: 'refuse' });
before = await places();
await b.js(`${q('.slot button')}.click()`);
await sleep(700);
say(/game is running/.test(await text('.why')) && (await text('h1')) === 'One update is ready' && (await places()) === before, 'a refusal is said beside the button and nothing moves');
await b.open({ mock: 'refuse', tab: 'games' });
await b.js(`document.querySelectorAll('[aria-label="Way to play"] button')[1].click()`);
await sleep(700);
say(
  (await b.js(`document.querySelector('[role=radio][aria-checked=true] .way-name').textContent.trim()`)) === 'Sharp' && /game is running/.test(await text('article .why')),
  'a refused way keeps the old one and says why',
);

await b.open({ mock: 'playing' });
say(!(await b.js(`!!${q('.slot button')}`)) && (await text('.figures dd')).startsWith('119'), 'a running game shows its figures and no button');

// The fan is the card's fan.
say(JSON.stringify(await spinning()) === '[0.52]', `the fan turns at the card's speed (${JSON.stringify(await spinning())})`);
await b.open({ mock: 'update' });
say((await spinning()).length === 0, 'a still fan stands still');
await b.media({ 'prefers-reduced-motion': 'reduce' });
await b.open({ mock: 'playing' });
say((await spinning()).length === 0, 'with reduced motion the fan stands');
await b.media({ 'prefers-reduced-motion': 'no-preference' });

// Tabs by keyboard; the panel closes with Escape and with Back.
await b.open({ mock: 'update' });
say((await b.js('location.hash')) === '' && (await text('[aria-selected=true]')).startsWith('Updates'), 'with an update waiting the page opens on Updates');
await b.js(`${q('#tab-updates')}.focus()`);
await key('ArrowRight');
say((await text('[aria-selected=true]')) === 'Tweaks' && (await b.js('document.activeElement.id')) === 'tab-tweaks', 'arrow keys walk the tabs');
const open = () => b.js(`${q('dialog')}.open`);
await b.js(`${q('[aria-label="Devices and look"]')}.click()`);
await sleep(300);
await key('Escape');
say(!(await open()), 'Escape closes the panel');
await b.js(`${q('[aria-label="Devices and look"]')}.click()`);
await sleep(300);
await b.js('history.back()');
await sleep(400);
say(!(await open()) && (await b.js('location.hash')) === '#tweaks', 'Back closes the panel and stays on the page');

// A palette holds over a reload, before the first paint.
await b.js(`${q('[aria-label="Devices and look"]')}.click()`);
await sleep(200);
await b.js(`[...document.querySelectorAll('button')].find((x) => x.textContent.trim() === 'Look').click()`);
await sleep(200);
await b.js(`[...document.querySelectorAll('[aria-label="Colours"] button')].find((x) => x.textContent.trim() === 'Nord').click()`);
await b.js('window.before = true');
await b.send('Page.reload');
await b.until(`!window.before && document.body?.dataset.ready === '1'`, 'reloaded');
say((await b.js('document.documentElement.dataset.theme')) === 'nord', 'the chosen palette is there after a reload');

// The line of changes on a phone: a swipe up scrolls, a tap and a flick move, keys reach the ends.
await b.size(390, 844, 3, true);
await b.open({ mock: 'update', tab: 'tweaks' });
const line = q('[role=slider]');
await b.js(`${line}.scrollIntoView({ block: 'center' })`);
await sleep(300);
const track = () => b.js(`(() => { const r = ${line}.getBoundingClientRect(); return { x: r.x, y: r.y + r.height / 2, w: r.width }; })()`);
const at = () => b.js(`Number(${line}.getAttribute('aria-valuenow'))`);
let t = await track();
const y0 = await b.js('scrollY');
await swipe(t.x + t.w / 2, t.y, 6, 200);
say((await b.js('scrollY')) < y0 - 80 && (await at()) === 6, 'a swipe up or down over the line scrolls the page and leaves the line alone');
await b.js(`${line}.scrollIntoView({ block: 'center' })`);
await sleep(300);
t = await track();
await touch('touchStart', [{ x: t.x + 2, y: t.y }]);
await touch('touchEnd', []);
await sleep(500);
say((await at()) === 1 && (await text('.head:not(.ghost) .what')) === 'Windows starts first', 'a tap moves there');
await swipe(t.x + 2, t.y, t.w * 0.5, 4);
say((await at()) >= 4, `a flick carries the handle (${await at()} of 6)`);
const off = await b.js(`(() => { const h = ${q('.handle')}.getBoundingClientRect(), s = document.querySelectorAll('.stop')[${await at()} - 1].getBoundingClientRect(); return Math.abs(h.x + h.width / 2 - s.x - s.width / 2); })()`);
say(off < 1, `it comes to rest on the point (${off.toFixed(2)} px off)`);
await b.js(`${line}.focus()`);
await key('End');
say((await at()) === 6, 'End goes to the newest');
await key('ArrowLeft');
say((await at()) === 5, 'arrows step through changes');
await b.js(`[...document.querySelectorAll('button')].find((x) => x.textContent.trim() === 'Undo this').click()`);
await sleep(900);
say((await b.js(`Number(${line}.getAttribute('aria-valuemax'))`)) === 5, 'Undo takes the change back');

// A new device goes on by itself once allowed.
await b.open({ mock: 'stranger-go' });
say((await text('.code')).endsWith('482 153'), 'a stranger sees its own code');
await b.until(`!!${q('.sheet')}`, 'let in');
say(true, 'and goes on by itself once allowed');

await b.size(1440, 900);
await b.open({ mock: 'update', then: `${q('[aria-label="Devices and look"]')}.click()` });
await b.js(`[...document.querySelectorAll('button')].find((x) => x.textContent.trim() === 'Add an agent').click()`);
await sleep(100);
await b.js(`(() => { const i = ${q('input')}; i.value = 'Claude'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
await sleep(100);
await b.js(`${q('.submit')}.click()`);
await sleep(700);
const token = await text('code');
await b.js(`[...document.querySelectorAll('button')].find((x) => x.textContent.trim() === 'Done').click()`);
await sleep(200);
say(!!token?.startsWith('lg_') && !(await b.js(`!!${q('code')}`)), 'an agent token is shown once');

const errors = b.errors.filter((e) => !/status of (401|404|409)/.test(e));
say(errors.length === 0, `no page errors, CSP refusals or outside requests ${errors.slice(0, 3).join(' | ')}`);
await b.stop();
console.log(`${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
