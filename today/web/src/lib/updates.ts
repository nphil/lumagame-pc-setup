// What a list of parts says about updates: which one runs, what has just arrived, what failed and is not yet read.
import { short } from './format.ts';
import type { Part } from './types.ts';

/** How long the PC may stay silent while its own app is replaced before that counts as no answer. */
export const RESTART_MS = 90_000;

export const running = (parts: Part[] | null): Part | undefined => parts?.find((p) => p.progress);

/** True while LumaGame itself is being replaced: the service is expected to be gone for a moment. */
export const replacingItself = (parts: Part[] | null): boolean => Boolean(parts?.some((p) => p.id === 'lumagame' && p.progress));

/** "Building 43 %", or the step alone where no share is known. */
export const stepText = ({ step, percent }: NonNullable<Part['progress']>): string => (percent == null ? step : `${step} ${percent}\u00a0%`);

/**
 * The versions that have just come through an update or its undo, as words by part. `from` keeps, between calls,
 * the version each run began with: a restarting PC app reports the new one before it says it is done.
 */
export function arrived(from: Map<string, string>, before: Part[] | null, after: Part[]): Record<string, string> {
  const out: Record<string, string> = {};
  for (const p of after) {
    const old = before?.find((o) => o.id === p.id)?.installed;
    if (p.progress) {
      const start = old ?? p.installed;
      if (start && !from.has(p.id)) from.set(p.id, start);
      continue;
    }
    const start = from.get(p.id) ?? old;
    from.delete(p.id);
    if (p.failed || !start || !p.installed || p.installed === start) continue;
    if (!p.can.includes('update') && !p.can.includes('undo')) continue;
    out[p.id] = `${p.installed} ${p.installed.localeCompare(start, undefined, { numeric: true }) < 0 ? 'is back' : 'is in'}`;
  }
  return out;
}

/** The first failure that has not been read in Updates, as one line. `seen` holds the sentences read, by part. */
export function trouble(parts: Part[] | null, seen: Record<string, string>): string {
  const p = parts?.find((p) => p.failed && !p.progress && seen[p.id] !== p.failed);
  return p ? `${short(p)}: ${p.failed}` : '';
}
