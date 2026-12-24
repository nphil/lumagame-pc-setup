// The shapes of web/fixtures/*.json, the contract with the program.

export type Now = {
  at: number;
  pc: { name: string; awake: boolean };
  playing: { game: string; title: string; way: string; since: number; on: string } | null;
  stream: { width: number; height: number; fps: number; hdr: boolean; codec: string; mbps: number; encode_ms: number | null } | null;
  game: { fps: number | null; shown: number | null } | null;
  card: {
    name: string;
    busy: number;
    celsius: number | null;
    watts: number | null;
    limit_watts: number | null;
    memory_used_mb: number;
    memory_mb: number;
    mhz: number;
    fan: number | null;
    held_by: string | null;
  } | null;
  processor: { name: string; busy: number };
  memory: { used_mb: number; total_mb: number };
};

export type Kind = 'tool' | 'driver' | 'game' | 'firmware' | 'setting';
export type Part = {
  id: string;
  kind: Kind;
  name: string;
  what: string;
  installed?: string | null;
  newest?: string | null;
  state: 'ok' | 'update' | 'off';
  can: ('update' | 'undo' | 'on' | 'off')[];
  minutes?: number;
  since?: number | null;
  checked?: number | null;
  game?: string;
  /** While an update or its undo runs. */
  progress: { step: 'Downloading' | 'Building' | 'Putting it in'; percent: number | null } | null;
  /** Why the last one did not work, until the next try. */
  failed: string | null;
};

export type Game = {
  id: string;
  title: string;
  store: string;
  engine?: string | null;
  art: { portrait?: string; hero?: string; logo?: string };
  last_played?: number | null;
  ways: { id: string; name: string; line: string }[];
  size: { wanted?: [number, number] | null; drawn?: [number, number] | null; state: 'right' | 'small' | 'unknown' };
  part?: string | null;
  settings: { key: string; name: string; kind: string; value: unknown; note: string | null }[];
};

export type Change = {
  id: string;
  at: number;
  what: string;
  detail?: string | null;
  by: string;
  from: string;
  to: string;
  brought?: string | null;
  undo: boolean;
};

export type Idea = {
  id: string;
  at: number;
  by: string;
  title: string;
  text: string;
  gain: string;
  cost: string;
  advice: 'do' | 'wait';
  source?: string | null;
  part?: string | null;
  state: 'open' | 'accepted' | 'dismissed';
  change?: unknown;
};

export type May = 'read' | 'suggest' | 'change' | 'admin';
export type Device = { id: string; name: string; kind: string; may: May[]; since: number; used: number; me: boolean };
export type Asking = { id: string; name: string; code: string; until: number };
export type Devices = { in: Device[]; asking: Asking[] };

export type Action = 'install' | 'update' | 'undo' | 'check' | 'remove' | 'stop';
export type Drive = { id: string; name: string; free: number; size: number; takes: boolean };
/** What the PC keeps of one game, and what Steam is at with it. */
export type Kept = {
  id: string;
  title: string;
  drive?: string;
  bytes?: number;
  version?: string;
  changed?: number;
  newer?: { version?: string; bytes?: number };
  before?: string;
  can: Action[];
  job?: { action: Action; step: string; percent?: number; done?: number; all?: number; left?: number };
  failed?: string;
};
export type Shelf = { drives: Drive[]; games: Kept[]; fetches: boolean; busy?: string };

export type Topics = { now: Now; parts: Part[]; games: Game[]; changes: Change[]; ideas: Idea[]; devices: Devices };
export type Topic = keyof Topics;
export type State = { [T in Topic]: Topics[T] | null };
