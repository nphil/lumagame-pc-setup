// What is open. The tab lives in the address, so a reload stays put; a panel is a history entry, so Back closes it.

export const TABS = [
  ['games', 'Games'],
  ['updates', 'Updates'],
  ['tweaks', 'Tweaks'],
  ['ideas', 'Ideas'],
] as const;
export type Tab = (typeof TABS)[number][0];
export type Panel = 'devices' | 'look';

const fromAddress = TABS.find(([id]) => `#${id}` === location.hash)?.[0] ?? null;

export const ui = $state<{ tab: Tab | null; panel: Panel | null }>({ tab: fromAddress, panel: null });

export function showTab(tab: Tab): void {
  ui.tab = tab;
  history.replaceState(history.state, '', `#${tab}`);
}

export function openPanel(panel: Panel): void {
  if (!ui.panel) history.pushState({ panel: true }, '');
  ui.panel = panel;
}

export function closePanel(): void {
  if (history.state?.panel) history.back();
  else ui.panel = null;
}

addEventListener('popstate', () => (ui.panel = null));
