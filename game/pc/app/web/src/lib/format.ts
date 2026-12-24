import type { May, Part } from './types.ts';

const TIME = new Intl.DateTimeFormat('en-US', { hour: 'numeric', minute: '2-digit' });
const DAY = new Intl.DateTimeFormat('en-US', { month: 'long', day: 'numeric' });

/** "Today, 5:50 PM", "Yesterday, 9:02 AM", "December 3, 9:02 AM". */
export function when(at: number, now = Date.now()): string {
  const midnight = new Date(now).setHours(0, 0, 0, 0);
  const day = at >= midnight ? 'Today' : at >= midnight - 86_400_000 ? 'Yesterday' : DAY.format(at);
  return `${day}, ${TIME.format(at)}`;
}

export function ago(at: number, now = Date.now()): string {
  const min = Math.floor((now - at) / 60_000);
  if (min < 2) return 'just now';
  if (min < 60) return `${min} min ago`;
  if (min < 24 * 60) return `${Math.floor(min / 60)} h ago`;
  const days = Math.floor(min / (24 * 60));
  return days === 1 ? 'yesterday' : `${days} days ago`;
}

export function resolution([width, height]: [number, number]): string {
  return width >= 3840 && height >= 2160 ? '4K' : `${height}p`;
}

/** As Windows counts: "82 GB", "4.2 GB", "640 MB". */
export function bytes(n: number): string {
  const gb = n / 2 ** 30;
  if (gb >= 10) return `${Math.round(gb)} GB`;
  return gb >= 1 ? `${gb.toFixed(1)} GB` : `${Math.round(n / 2 ** 20)} MB`;
}

export function mayWords(may: May[]): string {
  if (may.includes('admin')) return 'Everything, lets devices in';
  if (may.includes('change')) return 'Sees and changes';
  if (may.includes('suggest')) return 'Sees and suggests';
  return 'Only looks';
}

/** The name a person would use in a button: "Zelda", "Nvidia driver". */
export function short(part: Part): string {
  return part.name.length > 22 ? part.kind : part.name;
}
