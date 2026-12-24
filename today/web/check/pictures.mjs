// node check/pictures.mjs <folder>: a picture of every state, at a desktop window, a phone and a tablet.
import { mkdir, writeFile } from 'node:fs/promises';
import { sleep, start } from './browser.mjs';
import { SCREENS } from './screens.mjs';

const out = process.argv[2] ?? 'pictures';
await mkdir(out, { recursive: true });
const b = await start();
const shot = async (name, screen, [width, height, scale], options) => {
  await b.size(width, height, scale, width < 1100);
  await b.open(screen, options);
  await sleep(500);
  await writeFile(`${out}/${name}.webp`, await b.picture());
};
const DESK = [1440, 900, 1];
const PHONE = [390, 844, 2];
const TABLET = [1024, 768, 1.5];
for (const s of SCREENS) await shot(`desk-${s.name}`, s, DESK);
for (const s of SCREENS) await shot(`phone-${s.name}`, s, PHONE);
for (const name of ['start-update', 'games', 'tweaks']) await shot(`tablet-${name}`, SCREENS.find((s) => s.name === name), TABLET);
for (const name of ['start-update', 'games', 'tweaks']) await shot(`light-${name}`, SCREENS.find((s) => s.name === name), DESK, { scheme: 'light' });
await shot('wide-start-update', SCREENS[0], [2560, 1440, 1]);
await b.size(390, 844, 2, true);
await b.open(SCREENS[0]);
await sleep(500);
await writeFile(`${out}/phone-start-update-full.webp`, await b.picture('webp', true));
await b.stop();
