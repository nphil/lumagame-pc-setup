// Every screen and state: the mock's scenario, the tab, and what to tap once it is there.
const click = (selector) => `document.querySelector(${JSON.stringify(selector)}).click()`;
const press = (text) => `[...document.querySelectorAll('button')].find((b) => b.textContent.trim() === ${JSON.stringify(text)}).click()`;
const panel = click('[aria-label="Devices and look"]');
const type = `;setTimeout(() => { const i = document.querySelector('input'); i.value = 'Claude on the laptop'; i.dispatchEvent(new Event('input', { bubbles: true })); setTimeout(() => document.querySelector('.submit').click(), 50); }, 50)`;

export const SCREENS = [
  { name: 'start-update', mock: 'update' },
  { name: 'start-playing', mock: 'playing' },
  { name: 'start-asking', mock: 'asking' },
  { name: 'start-well', mock: 'well' },
  { name: 'start-many', mock: 'many' },
  { name: 'start-asleep', mock: 'asleep' },
  { name: 'start-no-answer', mock: 'offline' },
  { name: 'start-last-seen', mock: 'gone', then: 'new Promise((r) => setTimeout(r, 800))' },
  { name: 'empty-games', mock: 'empty', tab: 'games' },
  { name: 'empty-updates', mock: 'empty', tab: 'updates' },
  { name: 'empty-tweaks', mock: 'empty', tab: 'tweaks' },
  { name: 'empty-ideas', mock: 'empty', tab: 'ideas' },
  { name: 'games', mock: 'update', tab: 'games' },
  { name: 'games-small', mock: 'update', tab: 'games', then: `document.querySelectorAll('ul button')[1].click()` },
  { name: 'updates', mock: 'update', tab: 'updates' },
  { name: 'tweaks', mock: 'update', tab: 'tweaks' },
  { name: 'ideas', mock: 'update', tab: 'ideas' },
  { name: 'busy', mock: 'slow', then: click('.slot button') },
  { name: 'refused', mock: 'refuse', then: click('.slot button') },
  { name: 'refused-way', mock: 'refuse', tab: 'games', then: `document.querySelectorAll('[aria-label="Way to play"] button')[1].click()` },
  { name: 'devices', mock: 'update', then: panel },
  { name: 'devices-asking', mock: 'asking', then: panel },
  { name: 'devices-ending', mock: 'update', then: `${panel};setTimeout(() => ${click('[aria-label="End LumaGame TV"]')}, 50)` },
  { name: 'devices-token', mock: 'update', then: `${panel};setTimeout(() => { ${press('Add an agent')}${type} }, 50)` },
  { name: 'devices-no-admin', mock: 'noadmin', then: panel },
  { name: 'look', mock: 'update', then: `${panel};setTimeout(() => ${press('Look')}, 50)` },
  { name: 'stranger', mock: 'stranger', then: `new Promise((r) => setTimeout(r, 300))` },
];

/** Those also checked in every palette. */
export const THEMED = ['start-update', 'start-playing', 'games-small', 'updates', 'tweaks', 'ideas', 'refused', 'devices-asking'];
