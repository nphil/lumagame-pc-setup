// node check/smooth.mjs [phone|tablet|desktop]
// Drags, scrolls, tab changes and the turning fan, at normal speed and on a 4 times slower processor.
// Fails when a frame needs too much work or comes late. Exit code 2: the machine was too busy to judge.
import { availableParallelism, loadavg } from 'node:os';
import { sleep, start } from './browser.mjs';

const LIMIT = { 1: { work: 5, late: 0.01 }, 4: { work: 16, late: 0.12 } }; // ms of work per frame, share over 25 ms
const SCREENS = { phone: [390, 844, 3, true], tablet: [1024, 768, 2, true], desktop: [1440, 900, 1, false] };
const PARTS = ['FunctionCall', 'UpdateLayoutTree', 'Layout', 'PrePaint', 'Paint', 'Layerize', 'Commit'];
const b = await start();
const events = [];
b.on('Tracing.dataCollected', (p) => events.push(...p.value));
const touch = (type, points) => b.send('Input.dispatchTouchEvent', { type, touchPoints: points });
const mouse = (type, x, y) => b.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: type === 'mouseMoved' ? 0 : 1 });

async function measure(action) {
  events.length = 0;
  await b.js(`(() => { window.__f = []; let p = performance.now(); const t = (n) => { __f.push(n - p); p = n; window.__r = requestAnimationFrame(t); }; window.__r = requestAnimationFrame(t); })()`);
  await b.send('Tracing.start', { transferMode: 'ReportEvents', traceConfig: { includedCategories: ['devtools.timeline', 'disabled-by-default-devtools.timeline'] } });
  await action();
  const done = new Promise((r) => b.on('Tracing.tracingComplete', r));
  await b.send('Tracing.end');
  await done;
  const frames = JSON.parse(await b.js('(cancelAnimationFrame(__r), JSON.stringify(__f.slice(2)))'));
  const work = events.filter((e) => e.dur && PARTS.includes(e.name)).reduce((s, e) => s + (e.tdur ?? e.dur) / 1000, 0);
  return { frames: frames.length, late: frames.filter((f) => f > 25).length, worst: Math.round(Math.max(...frames)), work: +(work / frames.length).toFixed(2) };
}
const quiet = () => loadavg()[0] < availableParallelism() * 0.7;
async function judge(action, limit) {
  let best = null;
  let misses = 0;
  for (let i = 0; i < 6 && misses < 3; i++) {
    const r = await measure(action);
    if (r.work <= limit.work && r.late / r.frames <= limit.late) return { ...r, verdict: 'ok  ' };
    if (!best || r.work < best.work) best = r;
    if (r.work > limit.work * 1.5 || quiet()) misses++;
    else await sleep(3000);
  }
  return { ...best, verdict: misses >= 3 ? 'FAIL' : 'busy' };
}

let failed = 0;
let busy = 0;
for (const [name, [w, h, scale, isTouch]] of Object.entries(SCREENS).filter(([n]) => n.includes(process.argv[2] ?? '')))
  for (const slow of [1, 4]) {
    await b.send('Emulation.setCPUThrottlingRate', { rate: 1 });
    await b.size(w, h, scale, isTouch);
    const open = async (mock, tab) => {
      await b.send('Emulation.setCPUThrottlingRate', { rate: 1 });
      await b.open({ mock, tab });
      await sleep(600);
      await b.send('Emulation.setCPUThrottlingRate', { rate: slow });
    };
    const drag = async () => {
      const t = await b.js(`(() => { const r = document.querySelector('[role=slider]').getBoundingClientRect(); return { x: r.x, y: r.y + r.height / 2, w: r.width }; })()`);
      const x = (k) => t.x + 4 + (t.w - 8) * (0.5 + 0.5 * Math.cos((k / 150) * Math.PI * 4));
      if (isTouch) await touch('touchStart', [{ x: x(0), y: t.y }]);
      else await mouse('mousePressed', x(0), t.y);
      for (let k = 1; k <= 150; k++) {
        if (isTouch) touch('touchMove', [{ x: x(k), y: t.y }]);
        else mouse('mouseMoved', x(k), t.y);
        await sleep(8);
      }
      if (isTouch) await touch('touchEnd', []);
      else await mouse('mouseReleased', x(150), t.y);
      await sleep(400);
    };
    const scroll = async () => {
      for (let i = 0; i < 40; i++) {
        b.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: w * 0.75, y: h * 0.6, deltaX: 0, deltaY: i < 20 ? 30 : -30 });
        await sleep(16);
      }
      await sleep(300);
    };
    const tabs = async () => {
      for (const id of ['games', 'updates', 'tweaks', 'ideas']) {
        await b.js(`document.querySelector('#tab-${id}').click()`);
        await sleep(350);
      }
    };
    const runs = [
      ['drag along the changes', 'update', 'tweaks', `document.querySelector('[role=slider]').scrollIntoView({ block: 'center' })`, drag],
      ['scroll', 'update', 'tweaks', null, scroll],
      ['change tabs', 'update', 'updates', null, tabs],
      ['fan turning', 'playing', 'updates', null, () => sleep(1500)],
    ];
    for (const [what, mock, tab, prepare, action] of runs) {
      await open(mock, tab);
      if (prepare) await b.js(prepare);
      await sleep(200);
      const r = await judge(action, LIMIT[slow]);
      if (r.verdict === 'FAIL') failed++;
      if (r.verdict === 'busy') busy++;
      console.log(`${r.verdict} ${name}, ${slow === 1 ? 'normal' : '4x slower'}, ${what}: ${r.work} ms of work per frame, ${r.late} of ${r.frames} frames late, longest ${r.worst} ms`);
    }
  }
await b.stop();
console.log(failed ? `${failed} failed` : busy ? `${busy} not judged, the machine was too busy` : 'all smooth');
process.exit(failed ? 1 : busy ? 2 : 0);
