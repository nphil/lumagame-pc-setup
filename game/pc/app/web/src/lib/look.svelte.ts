// The saved look. public/theme.js applies it, before the first paint and again on every change.

export type Mode = 'auto' | 'light' | 'dark';
export type Scheme = 'light' | 'dark';
export type Look = { mode: Mode; light: string; dark: string };

declare global {
  interface Window {
    applyLook(): void;
  }
}

const KEY = 'lumagame.look';

function read(): Look {
  let saved: Partial<Look> = {};
  try {
    saved = JSON.parse(localStorage.getItem(KEY) ?? '{}');
  } catch {
    /* unreadable: the defaults */
  }
  return { mode: saved.mode === 'light' || saved.mode === 'dark' ? saved.mode : 'auto', light: saved.light || 'lucent-light', dark: saved.dark || 'lucent-dark' };
}

export const look = $state<Look>(read());

export function setLook(change: Partial<Look>): void {
  Object.assign(look, change);
  try {
    localStorage.setItem(KEY, JSON.stringify(look));
  } catch {
    /* private window: the choice lasts until it closes */
  }
  window.applyLook();
}

/** Rosé Pine first: the house palette, under its own name. */
export const PALETTES: Record<Scheme, [id: string, name: string][]> = {
  dark: [
    ['lucent-dark', 'Lucent'],
    ['rose-pine', 'Rosé Pine'],
    ['rose-pine-moon', 'Rosé Pine Moon'],
    ['catppuccin-mocha', 'Catppuccin Mocha'],
    ['catppuccin-macchiato', 'Catppuccin Macchiato'],
    ['catppuccin-frappe', 'Catppuccin Frappé'],
    ['tokyo-night', 'Tokyo Night'],
    ['tokyo-night-storm', 'Tokyo Night Storm'],
    ['dracula', 'Dracula'],
    ['nord', 'Nord'],
    ['gruvbox-dark', 'Gruvbox'],
    ['everforest-dark', 'Everforest'],
    ['solarized-dark', 'Solarized'],
    ['one-dark', 'One Dark'],
    ['monokai', 'Monokai'],
    ['night-owl', 'Night Owl'],
    ['ayu-mirage', 'Ayu Mirage'],
    ['github-dark', 'GitHub'],
    ['kanagawa-wave', 'Kanagawa'],
    ['nightfox', 'Nightfox'],
    ['material-palenight', 'Palenight'],
  ],
  light: [
    ['lucent-light', 'Lucent'],
    ['rose-pine-dawn', 'Rosé Pine Dawn'],
    ['catppuccin-latte', 'Catppuccin Latte'],
    ['tokyo-night-day', 'Tokyo Night Day'],
    ['alucard', 'Alucard'],
    ['gruvbox-light', 'Gruvbox'],
    ['everforest-light', 'Everforest'],
    ['solarized-light', 'Solarized'],
    ['one-light', 'One Light'],
    ['night-owl-light', 'Night Owl'],
    ['ayu-light', 'Ayu'],
    ['github-light', 'GitHub'],
    ['kanagawa-lotus', 'Kanagawa Lotus'],
    ['dayfox', 'Dayfox'],
    ['dawnfox', 'Dawnfox'],
    ['material-lighter', 'Material Lighter'],
    ['oxocarbon-light', 'Oxocarbon'],
    ['flexoki-light', 'Flexoki'],
    ['modus-operandi', 'Modus Operandi'],
    ['papercolor-light', 'PaperColor'],
    ['selenized-light', 'Selenized'],
  ],
};
