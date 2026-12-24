import { short } from './format.ts';
import type { Link } from './events.ts';
import type { Now, Part, State } from './types.ts';
import { running, stepText, trouble } from './updates.ts';

export type Action =
  | { do: 'update'; label: string; ids: string[] }
  | { do: 'tab'; label: string; tab: 'updates' }
  | { do: 'devices'; label: string }
  | { do: 'retry'; label: string };

export type Headline = {
  kind: 'loading' | 'offline' | 'restarting' | 'asleep' | 'playing' | 'updating' | 'asking' | 'updates' | 'well';
  title: string;
  sub: string;
  action: Action | null;
  /** A failed update that has not been read yet, said under the headline. */
  trouble?: string;
};

const COUNT = ['No', 'One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine'];

export const updatable = (parts: Part[] | null): Part[] => (parts ?? []).filter((p) => p.state === 'update' && p.can.includes('update') && !p.progress);

type Context = {
  mayUpdate?: boolean;
  /** The PC app is replacing itself, so its silence is expected. */
  restarting?: boolean;
  /** Failures already read in Updates, by part. */
  seen?: Record<string, string>;
};

/** The one thing that matters now, the one button that does it, and a failure not read yet. */
export function headline(state: State, link: Link, { mayUpdate = true, restarting = false, seen = {} }: Context = {}): Headline {
  if (link === 'offline')
    return restarting
      ? { kind: 'restarting', title: 'Starting the new version', sub: 'One moment.', action: null }
      : { kind: 'offline', title: 'No answer from your PC', sub: 'It may be asleep or switched off.', action: { do: 'retry', label: 'Try again' } };
  return { ...matter(state, mayUpdate), trouble: trouble(state.parts, seen) };
}

function matter(state: State, mayUpdate: boolean): Headline {
  const now: Now | null = state.now;
  if (!now) return { kind: 'loading', title: 'Asking your PC', sub: 'One moment.', action: null };
  if (!now.pc.awake) return { kind: 'asleep', title: 'Your PC is asleep', sub: 'Nothing runs until it wakes.', action: null };

  if (now.playing) {
    const way = state.games?.find((g) => g.id === now.playing!.game)?.ways.find((w) => w.id === now.playing!.way)?.name;
    return { kind: 'playing', title: now.playing.title, sub: `${way ? `${way} on` : 'Playing on'} ${now.playing.on}`, action: null };
  }

  const busy = running(state.parts);
  if (busy) return { kind: 'updating', title: `${short(busy)} is being updated`, sub: stepText(busy.progress!), action: null };

  const asking = state.devices?.asking[0];
  if (asking)
    return {
      kind: 'asking',
      title: `${asking.name} asks to be let in`,
      sub: 'Compare its code before you allow it.',
      action: { do: 'devices', label: 'Show the code' },
    };

  const updates = updatable(state.parts);
  if (updates.length) {
    const careful = updates.some((p) => p.kind === 'driver' || p.kind === 'firmware');
    const one = updates.length === 1;
    const title = one ? 'One update is ready' : `${COUNT[updates.length] ?? updates.length} updates are ready`;
    const sub = one ? 'Everything else runs as it should.' : updates.map(short).join(', ');
    // A driver or firmware is never installed as part of a bundle: each waits for its own tap.
    const action: Action | null = !mayUpdate
      ? null
      : one
        ? { do: 'update', label: `Update ${short(updates[0])}`, ids: [updates[0].id] }
        : careful
          ? { do: 'tab', label: 'See the updates', tab: 'updates' }
          : { do: 'update', label: 'Update all', ids: updates.map((p) => p.id) };
    return { kind: 'updates', title, sub, action };
  }

  if (!state.parts) return { kind: 'loading', title: 'Asking your PC', sub: 'One moment.', action: null };
  // What is out and cannot be put in from here is said, and nothing is claimed to be up to date that is not.
  const out = state.parts.filter((p) => p.state === 'update');
  const sub = !out.length ? 'Everything is up to date.' : out.length === 1 ? `${short(out[0])} ${out[0].newest} is out.` : `Newer ones are out: ${out.map(short).join(', ')}.`;
  return { kind: 'well', title: 'All is well', sub, action: null };
}

export type Fact = { icon: 'thermometer' | 'gauge' | 'tv' | 'memory' | 'zap'; value: string; label: string };

/** Up to three readings under the headline; only what was measured. */
export function facts(now: Now | null): Fact[] {
  if (!now) return [];
  const out: Fact[] = [];
  const { card, stream, game } = now;
  if (card?.celsius != null) out.push({ icon: 'thermometer', value: `${Math.round(card.celsius)}°`, label: 'Graphics card temperature' });
  const fps = game?.fps ?? stream?.fps;
  if (fps != null) out.push({ icon: 'gauge', value: `${Math.round(fps)} fps`, label: 'Pictures a second' });
  else if (card) out.push({ icon: 'gauge', value: `${card.busy} %`, label: 'Graphics card in use' });
  if (stream)
    out.push({ icon: 'tv', value: `${stream.width >= 3840 ? '4K' : `${stream.height}p`}${stream.hdr ? ' HDR' : ''}`, label: 'Picture sent to the TV' });
  else if (now.memory.total_mb)
    out.push({ icon: 'memory', value: `${Math.round(now.memory.used_mb / 1024)} of ${Math.round(now.memory.total_mb / 1024)} GB`, label: 'Memory in use' });
  return out;
}
