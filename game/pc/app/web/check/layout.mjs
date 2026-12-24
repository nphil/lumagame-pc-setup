// node check/layout.mjs [text]     (SHARD=0/4 runs a quarter)
// Every screen at every width, dark and light, 200 % text, reduced motion and all 42 palettes: nothing overflows,
// nothing is cut off or hidden, text has contrast, fingers have 44 px, and the page raises no error.
import { readFile } from 'node:fs/promises';
import { sleep, start } from './browser.mjs';
import { SCREENS, THEMED } from './screens.mjs';

const source = await readFile(new URL('../src/lib/look.svelte.ts', import.meta.url), 'utf8');
const list = source.slice(source.indexOf('PALETTES'));
const themes = [...list.matchAll(/\['([a-z0-9-]+)', '/g)].map((m) => ({ id: m[1], scheme: m.index < list.indexOf('light: [') ? 'dark' : 'light' }));
if (themes.length !== 42) throw new Error(`${themes.length} palettes`);

const inPage = (wide) => {
  const rgb = (s) => {
    const m = s.match(/-?[\d.]+(e-?\d+)?/g)?.map(Number) ?? [0, 0, 0, 0];
    return /^color\(srgb/.test(s) ? [m[0] * 255, m[1] * 255, m[2] * 255, m[3] ?? 1] : [m[0], m[1], m[2], m[3] ?? 1];
  };
  const over = (a, b) => [0, 1, 2].map((i) => a[i] * a[3] + b[i] * (1 - a[3])).concat(1);
  const lum = (c) => {
    const f = (v) => ((v /= 255), v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
    return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]);
  };
  const ratio = (a, b) => {
    const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
    return (x + 0.05) / (y + 0.05);
  };
  const canvas = rgb(getComputedStyle(document.documentElement).backgroundColor);
  // What lies under a text: every translucent layer up to the canvas, the tab's sliding pill included.
  const behind = (e) => {
    const stack = [];
    for (let n = e; n && n !== document.documentElement; n = n.parentElement) {
      if (n.getAttribute?.('aria-selected') === 'true') stack.push(rgb(getComputedStyle(document.querySelector('.pill')).backgroundColor));
      const c = rgb(getComputedStyle(n).backgroundColor);
      if (c[3] > 0) stack.push(c);
      if (c[3] >= 1 || n.tagName === 'DIALOG') break;
    }
    return stack.reverse().reduce((b, c) => over(c, b), canvas);
  };
  const opacity = (e) => {
    let o = 1;
    for (let n = e; n; n = n.parentElement) o *= +getComputedStyle(n).opacity;
    return o;
  };
  const found = [];
  // Against the screen's width: a phone zooms out to fit a page that is too wide, and innerWidth grows with it.
  if (document.documentElement.scrollWidth > wide + 1) found.push(`page is ${document.documentElement.scrollWidth} px wide`);
  const root = document.querySelector('dialog[open]') ?? document.body;
  const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const seen = new Set();
  while (walk.nextNode()) {
    const text = walk.currentNode.textContent.trim();
    const e = walk.currentNode.parentElement;
    if (!text || seen.has(e) || e.closest('script,style,.sr,[hidden],svg')) continue;
    seen.add(e);
    const box = e.getBoundingClientRect();
    const css = getComputedStyle(e);
    if (css.visibility === 'hidden' || e.closest('.veiled')) continue;
    const name = `"${text.slice(0, 28)}"`;
    if (!box.width || !box.height) {
      if (e.getClientRects().length) found.push(`${name} has collapsed to nothing`);
      continue;
    }
    // Words on a picture cannot be judged from styles: the shade under them is looked at in the pictures.
    if (opacity(e) > 0.9 && !e.closest('.art:has(img)')) {
      const bg = behind(e);
      const px = parseFloat(css.fontSize);
      const need = px >= 24 || (px >= 18.6 && +css.fontWeight >= 700) ? 3 : 4.5;
      const r = ratio(over(rgb(css.color), bg), bg);
      if (r < need) found.push(`${name} contrast ${r.toFixed(2)}`);
    }
    const range = document.createRange();
    range.selectNodeContents(walk.currentNode);
    const ink = range.getBoundingClientRect();
    if (ink.right > innerWidth + 1) found.push(`${name} ends at ${Math.round(ink.right)} px`);
    if (/hidden|clip/.test(css.overflowX) && e.scrollWidth > e.clientWidth + 1) found.push(`${name} is cut off`);
    for (let n = e; n && n !== document.body; n = n.parentElement) {
      const c = getComputedStyle(n);
      const r = n.getBoundingClientRect();
      // Words wider than their button or box, whether or not it clips.
      if (n.matches('button, li, article, .sheet, .detail') && (ink.left < r.left - 1 || ink.right > r.right + 1)) {
        found.push(`${name} spills out of ${n.tagName.toLowerCase()}.${n.classList[0] ?? ''}`);
        break;
      }
      if (/auto|scroll/.test(c.overflowY + c.overflowX)) break;
      if (/hidden|clip/.test(c.overflowY) && (ink.top < r.top - 1 || ink.bottom > r.bottom + 1)) {
        found.push(`${name} is hidden by its frame`);
        break;
      }
    }
  }
  if (innerWidth < 1100)
    for (const b of root.querySelectorAll('button, a, input, [role=slider]')) {
      const r = b.getBoundingClientRect();
      if (r.width && Math.min(r.width, r.height) < 43.9) found.push(`small target ${(b.ariaLabel ?? b.textContent).trim().slice(0, 20)} ${Math.round(r.width)}x${Math.round(r.height)}`);
    }
  return [...new Set(found)].slice(0, 6);
};

const only = process.argv[2] ?? '';
const [part, parts] = (process.env.SHARD ?? '0/1').split('/').map(Number);
const b = await start();
const problems = [];
let views = 0;
let count = 0;
async function check(label, screen, width, { zoom = 1, theme, scheme = 'dark', motion = 'no-preference', height = 900 } = {}) {
  if (count++ % parts !== part) return;
  const before = b.errors.length;
  await b.size(width, height, 1, width < 1100);
  await b.media({ 'prefers-reduced-motion': motion });
  try {
    await b.open({ ...screen, then: undefined }, { theme, scheme });
    if (zoom > 1) await b.js(`document.documentElement.style.fontSize = '${16 * zoom}px'`);
    if (screen.then) await b.js(screen.then);
    await sleep(screen.then ? 700 : 350);
    // A colour half way through a change is not one anybody reads.
    await b.js(`Promise.all(document.getAnimations().filter((a) => a instanceof CSSTransition).map((a) => a.finished.catch(() => {}))).then(() => true)`);
    const found = await b.js(`(${inPage})(${width})`);
    views++;
    // The unanswered scenarios drop requests on purpose.
    const errors = /no-answer|last-seen|restarting/.test(screen.name) ? [] : b.errors.slice(before).filter((e) => !/status of (401|404|409)/.test(e));
    if (found.length || errors.length) problems.push(`${label}: ${[...found, ...errors].join('; ')}`);
  } catch (e) {
    problems.push(`${label}: ${e.message}`);
  }
}

for (const screen of SCREENS.filter((s) => s.name.includes(only))) {
  for (const w of [320, 390, 768, 1024, 1440, 2560]) {
    for (const scheme of ['dark', 'light']) await check(`${scheme} ${w} ${screen.name}`, screen, w, { scheme, height: w === 2560 ? 1440 : 900 });
    await check(`200% ${w} ${screen.name}`, screen, w, { zoom: 2 });
  }
  for (const w of [390, 1440]) await check(`reduced motion ${w} ${screen.name}`, screen, w, { motion: 'reduce' });
}
if (!only)
  for (const { id, scheme } of themes)
    for (const screen of SCREENS.filter((s) => THEMED.includes(s.name))) await check(`${id} ${screen.name}`, screen, 1440, { theme: id, scheme });
await b.stop();
console.log(`${views} views, ${problems.length} with a problem`);
for (const p of problems.slice(0, 80)) console.log(p);
process.exit(problems.length ? 1 : 0);
