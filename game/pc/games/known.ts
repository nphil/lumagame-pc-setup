// Games whose folder says neither what they are nor which of its programs starts them: console games recompiled for the PC, which come
// with a builder and a launcher and keep the game in between.
import fs from "node:fs";
import path from "node:path";
import { folders, json, list } from "./files.ts";
import type { Note } from "./folder.ts";

export interface Known {
  title: string;
  console: string;
  /** What `game.json` would say of it; one in the folder wins. */
  facts: Pick<Note, "developer" | "publisher" | "genres" | "players">;
  /** The game at SteamGridDB, whose plugin then offers its other pictures. */
  sgdb: string;
  art: { portrait: string; hero: string; logo: string };
  start: Start;
  /** Other ways to play it, each listed beside it. */
  ways: Way[];
}
export interface Way {
  /** Behind the game's own id, for as long as the way is offered. */
  id: string;
  /** Short, so that a list shows all of it. Punktfunk leaves out what stands in brackets. */
  title: string;
  start: Start;
}
export interface Start {
  /** NAME=value for this program alone. */
  env?: string[];
  program: string;
  args: string[];
}
const CDN = "https://cdn2.steamgriddb.com";
/** Where setup.ps1 puts frame generation, and Nvidia's part of it, which Longshot does not bring (../frames.cs). */
export const FRAMES = "C:\\ProgramData\\LumaGame\\frames";
const STREAMLINE = `${FRAMES}\\streamline`;

/** What `dir` holds, when it is one of these; `null` when it is one that has nothing to start yet. */
export function known(dir: string, streamline = STREAMLINE): Known | null | undefined {
  const title = "The Legend of Zelda: Ocarina of Time";
  const start = longshot(dir, SHARP);
  return (
    start && {
      title,
      console: "Switch 2",
      facts: { developer: "Nintendo EPD", publisher: "Nintendo", genres: ["Action-adventure"], players: 1 },
      sgdb: "5532594",
      art: {
        portrait: `${CDN}/grid/2644a3967c43b879d262ec0d06de3801.png`,
        hero: `${CDN}/hero/935c2b9041e0a7dad499e2b7bd0ee546.png`,
        logo: `${CDN}/logo/b0193de7b34f7a21669f60a421e8f904.png`,
      },
      start,
      ways: [
        { id: "quick", title: "Zelda quick", start: longshot(dir, QUICK, ["HOS_FPS_MAX=90"])! },
        ...(fs.existsSync(streamline)
          ? [
              { id: "120", title: "Zelda 120 fps", start: longshot(dir, SMOOTH)! },
              { id: "rt", title: "Zelda ray tracing", start: longshot(dir, RAY_TRACING)! },
            ]
          : []),
      ],
    }
  );
}

/** What a start from the TV sets for Longshot, for that start alone: its `--set` leaves the player's own settings as they are. One it does
 *  not know, in another version, is left out by it.
 *
 *  The stream is the TV's own size and HDR10. The TV has already taken the sticks' dead zone, and a program that gets in front must not leave
 *  the pad, the sound or the game standing.
 *
 *  A choice is its place in the list: v4.3.0's renderer reads the names too, its own mods (the HDR's tone among them) do not. */
const ALWAYS = [
  "system/graphics:fullscreen=1",
  "system/graphics:fullscreen_mode=1", // Borderless
  "system/graphics:output_res=3840x2160",
  "system/shadows:shadow_resolution=3", // Highest
  "system/graphics:nvidia_reflex=2", // On + Boost
  "system/hdr:hdr=2", // Native, the game's own
  "system/hdr:hdr_peak_brightness=1000",
  "system/hdr:hdr_paper_white=200",
  "system/controls:controller_in_background=1",
  "system/controls:stick_dead_zone_percent=2",
  "system/gameplay:pause_in_background=0",
  "system/audio:mute_in_background=0",
  "system/skip-title:skip_title_screen=1", // Play goes straight to the newest save
];

/* The pictures below are what an RTX 3080 and an i7-12700K hold while they stream (the game's own benchmark in its three places, 2026-12-23,
 * Windows on High performance): docs/lumagame/pc-setup.md, "Zelda's picture". */

/** 60 frames, the console's, each one drawn by the game: the sharpest picture, and nothing between the stick and what it does. */
const SHARP = [
  ...ALWAYS,
  "system/graphics:resolution=92%",
  "system/detail:view_distance_preset=6", // Extreme
  "system/graphics:vsync=0", // Auto: no wait and no tearing
  "system/graphics:frame_rate_cap=2", // 60
  "system/graphics:frame_generation=0", // Off
];

/** Up to 90 frames, each drawn by the game from a smaller picture: the stick is answered 14 ms sooner than with `SHARP`, and motion is a little less
 *  even (docs/lumagame/latency.md). Longshot's own list of limits has none between 60 and 120, hence HOS_FPS_MAX. */
const QUICK = [
  ...ALWAYS,
  "system/graphics:resolution=58%",
  "system/graphics:dlss_model=5", // CNN (F)
  "system/detail:view_distance_preset=5", // Ultra
  "system/graphics:vsync=0", // Auto
  "system/graphics:frame_generation=0", // Off
];

/** Every second frame is Nvidia's own, by way of Streamline (../frames.cs). */
const MADE_UP = [
  "system/detail:view_distance_preset=5", // Ultra
  "system/graphics:frame_generation=2", // Fixed
  "system/graphics:frame_generation_multiplier=2",
  "system/graphics:frame_generation_by=0", // DLSS FG
  "system/graphics:dlss_fg_through=0", // Streamline
  "system/graphics:vsync=2", // Off: otherwise Nvidia's Reflex keeps what is shown 3 % below the screen's rate, 58 frames of the game's instead of 60
];

/** 120 frames, 60 of them the game's. DLSS's first transformer would look better, and takes 1 to 3 of those 60. */
const SMOOTH = [
  ...ALWAYS,
  ...MADE_UP,
  "system/graphics:resolution=58%",
  "system/graphics:dlss_model=5", // CNN (F)
  "system/graphics:frame_rate_cap=2", // 60
];

/** 60 frames, 30 of them the game's, with its light traced. */
const RAY_TRACING = [
  ...ALWAYS,
  ...MADE_UP,
  "system/graphics:resolution=67%",
  "system/graphics:frame_rate_cap=1", // 30
  "system/graphics:rt_ambient_occlusion=2", // Medium
  "system/graphics:rt_sun_shadows=1",
  "system/graphics:rt_global_illumination=1",
  "system/graphics:rt_reflections=1",
  "system/graphics:rt_reflections_roughness=1", // Medium
];

/** One `--set=` takes several, with a comma between them. Punktfunk hands a program 32 arguments of 256 characters at most. */
const given = (sets: string[]): string[] => {
  const args: string[] = [];
  for (const set of sets) {
    const last = args.at(-1);
    if (last && last.length + set.length < 256) args[args.length - 1] = `${last},${set}`;
    else args.push(`--set=${set}`);
  }
  return args;
};

/** Longshot (git.magicbean.dev/MagicBeanDev/Longshot) builds the game once per installed version. Its guide allows one way to start it:
 *  `Longshot.exe` of the version with the player's profile. `longshot-game.exe` refuses alone, and `LongshotLauncher.exe` stops at its
 *  own window. The launcher's updates add a version folder, so the newest built one is looked for each time. */
function longshot(dir: string, sets: string[], env: string[] = []): Start | null | undefined {
  let found = false;
  const built: { version: string; at: number }[] = [];
  let level = [dir];
  for (let depth = 0; depth <= 5 && level.length > 0; depth++) {
    for (const at of level) {
      const names = list(at).map((e) => e.name.toLowerCase());
      if (!names.some((name) => /^longshot(launcher.*)?\.exe$/.test(name))) continue;
      found = true;
      if (!names.includes("longshot.exe")) continue;
      // One build for the game as it is, and one for each set of mods that brings code.
      const games = folders(path.join(at, "builds")).map((name) => changed(path.join(at, "builds", name, "longshot-game.exe")));
      const latest = Math.max(0, ...games);
      if (latest > 0) built.push({ version: at, at: latest });
    }
    // The cache and the builder's own folder hold gigabytes of tools and no version.
    level = level.flatMap((at) => folders(at).filter((f) => !/^(cache|builds|longshot-builder)$/i.test(f)).map((f) => path.join(at, f)));
  }
  if (!found) return undefined;
  const version = built.sort((a, b) => b.at - a.at)[0]?.version;
  if (!version) return null;
  // `versions/<version>` beside `profiles/<id>`; a version set up without the launcher has its profile inside and finds it itself. Longshot
  // would find the launcher's by the launcher's settings, but looks for those in the account it runs in, which is not the player's own.
  const data = path.join(version, "..", "..");
  const profiles = folders(path.join(data, "profiles")).filter((id) => fs.existsSync(path.join(data, "profiles", id, "profile.json")));
  const used = (id: string) => Math.max(...["profile.json", "saves/save", "settings/settings.toml"].map((f) => changed(path.join(data, "profiles", id, f))));
  const settings = json(path.join(data, "launcher-settings.json"));
  const profile =
    [settings.startupProfile, settings.currentProfile].find((id) => profiles.includes(String(id))) ??
    profiles.sort((a, b) => used(b) - used(a))[0];
  // With its tools the launcher keeps the graphics programs it made ready for each version. An account that is not told where makes its own
  // while it plays, which stutters; and one session that missed more than 500 of them has Longshot load all of them before the title from then on:
  // 39 s more at every start, and hitches of up to 0.45 s where it has let go of them again (2026-12-23). `create` keeps it from that.
  const tools = [data, path.join(data, "..", "cache")].map((at) => path.join(at, "longshot-builder")).find((at) => fs.existsSync(path.join(at, "shaders")));
  return {
    env: [...(tools ? [`LONGSHOT_CACHE=${tools}`, "RX_VK_LOAD=create"] : []), ...env],
    program: path.join(version, "Longshot.exe"),
    args: [...(profile ? ["--profile", path.join(data, "profiles", String(profile))] : []), ...given(sets)],
  };
}

const changed = (at: string): number => fs.statSync(at, { throwIfNoEntry: false })?.mtimeMs ?? 0;
