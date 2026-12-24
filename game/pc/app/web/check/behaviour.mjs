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

// An update from the press to done, and back with Undo: the row says each state and keeps its height throughout,
// on the desktop and on a narrow phone with twice the text.
const row = (name) => `[...document.querySelectorAll('#panel li')].find((li) => li.querySelector('.title')?.textContent === ${JSON.stringify(name)})`;
const press = (label) => b.js(`document.querySelector('[aria-label="${label}"]').click()`);
/** Notes every state a row goes through: its words, its height, how many buttons can be pressed, its bar. */
const record = (name) =>
  b.js(`(() => {
    const seen = (window.seen = []);
    const look = () => {
      const li = ${row(name)};
      if (!li) return;
      seen.push({
        line: li.querySelector('.says .line:not(.ghost)').textContent.replaceAll('\\u00a0', ' '),
        height: Math.round(li.getBoundingClientRect().height),
        buttons: [...li.querySelectorAll('button')].filter((x) => !x.closest('[inert]') && getComputedStyle(x).visibility === 'visible').length,
        bar: !!li.querySelector('[role=progressbar]'),
        title: document.querySelector('h1').textContent,
      });
    };
    look();
    new MutationObserver(look).observe(document.querySelector('.app'), { subtree: true, childList: true, characterData: true, attributes: true });
  })()`);
const states = () => b.js('window.seen');
const rowSays = (name, words) => b.until(`${row(name)}?.querySelector('.says .line:not(.ghost)').textContent.includes(${JSON.stringify(words)})`, words);
const during = (all) => all.filter((s) => s.bar);
const steady = (all) => new Set(all.map((s) => s.height)).size === 1;

for (const [where, width, height, zoom] of [['desktop', 1440, 900, 1], ['360 px, 200 % text', 360, 780, 2]]) {
  await b.size(width, height, 1, width < 1100);
  await b.open({ mock: 'update', tab: 'updates' });
  if (zoom > 1) await b.js(`document.documentElement.style.fontSize = '${16 * zoom}px'`);
  await sleep(300);
  await record('Zelda');
  await press('Update Zelda');
  await rowSays('Zelda', 'is in');
  let all = await states();
  say(
    during(all).some((s) => /^Building 40 %$/.test(s.line)) && during(all).some((s) => s.line === 'Checking') && during(all).every((s) => s.buttons === 0),
    `${where}: an update shows its step and share, a bar and no button`,
  );
  say(during(all).every((s) => s.title === 'Zelda is being updated') && all.at(-1).title === 'All is well', `${where}: the headline says it too`);
  say(all.at(-1).line === '4.3.1 is in' && all.at(-1).buttons === 1, `${where}: done says the version and offers Undo`);
  say(steady(all), `${where}: the row keeps its height through an update (${[...new Set(all.map((s) => s.height))].join(', ')})`);
  await record('Zelda');
  await press('Undo Zelda');
  await rowSays('Zelda', 'is back');
  all = await states();
  say(during(all).length > 0 && during(all).every((s) => s.buttons === 0) && all.at(-1).line === '4.3.0 is back', `${where}: Undo goes the same way`);
  say(steady(all), `${where}: the row keeps its height through an undo (${[...new Set(all.map((s) => s.height))].join(', ')})`);
}

await b.size(1440, 900);
await b.open({ mock: 'update', tab: 'tweaks' });
say((await b.js(`fetch('/api/v1/parts/longshot/update', { method: 'POST' }).then((r) => r.status)`)) === 400, 'the pretend service refuses an update with no version, as the real one does');

// A failure says why, offers another try, and the start screen says it until it was seen in Updates.
await b.open({ mock: 'breaks', tab: 'updates' });
await record('Zelda');
await press('Update Zelda');
await rowSays('Zelda', 'broke off');
let all = await states();
say(all.at(-1).buttons === 1 && (await b.js(`!!document.querySelector('[aria-label="Try again: Zelda"]')`)) && steady(all), 'a failure takes the line and offers Try again, in the same height');
await press('Try again: Zelda');
await rowSays('Zelda', 'is in');
say(true, 'and the next try brings it in');

await b.size(390, 844, 2, true);
await b.open({ mock: 'failed', tab: 'games' });
say((await text('.why')) === 'Zelda: The download broke off.', 'the start screen says a failure that was not read yet');
await b.js(`${q('#tab-updates')}.click()`);
await sleep(100);
await b.js(`${row('Zelda')}.scrollIntoView({ block: 'center' })`);
await sleep(400);
say((await text('.why')) === '', 'and stops once it was seen in Updates');
await b.js('scrollTo(0, 0)');
await sleep(200);
say((await text('.why')) === '', 'and does not say it again');

// Update all: one after the other, each with the version shown. The pretend service refuses a second one at a time.
await b.size(1440, 900);
await b.open({ mock: 'two', tab: 'updates' });
await record('Frame generation');
await b.js(`${q('.slot button')}.click()`);
await rowSays('Zelda', 'is in');
await rowSays('Frame generation', 'is in');
all = await states();
say(all.some((s) => s.bar) && !all.some((s) => /running/.test(s.line)), 'Update all brings them in one after the other');

// The PC app replacing itself is not "no answer", unless it stays away.
await b.open({ mock: 'restart', tab: 'updates' });
await record('LumaGame on the PC');
await press('Update LumaGame on the PC');
await b.until(`${q('h1')}.textContent === 'Starting the new version'`, 'restarting');
say(!(await b.js(`!!${q('.stale')}`)), 'while the PC app restarts the page says so and calls nothing stale');
await rowSays('LumaGame on the PC', '0.2.0 is in');
all = await states();
say(!all.some((s) => /No answer/.test(s.title)) && steady(all), 'it comes back without ever saying no answer');

// Silence longer than the grace (shortened here) is an ordinary no answer.
const { identifier } = await b.send('Page.addScriptToEvaluateOnNewDocument', {
  source: 'const later = window.setTimeout.bind(window); window.setTimeout = (fn, ms, ...rest) => later(fn, ms === 90000 ? 1500 : ms, ...rest);',
});
await b.open({ mock: 'restarting' });
await b.until(`${q('h1')}.textContent === 'Starting the new version'`, 'restarting');
await b.until(`${q('h1')}.textContent === 'No answer from your PC'`, 'gave up');
say(true, 'after the grace it is no answer from the PC');
await b.send('Page.removeScriptToEvaluateOnNewDocument', { identifier });

const errors = b.errors.filter((e) => !/status of (400|401|404|409)|ERR_(EMPTY_RESPONSE|CONNECTION|INCOMPLETE)|Failed to load resource/.test(e));
say(errors.length === 0, `no page errors, CSP refusals or outside requests ${errors.slice(0, 3).join(' | ')}`);
await b.stop();
console.log(`${passed} passed, ${failed} failed`);
process.exit(failed ? 1 : 0);
