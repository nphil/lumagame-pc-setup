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
}
export interface Start {
  /** NAME=value for this program alone. */
  env?: string[];
  program: string;
  args: string[];
}
const CDN = "https://cdn2.steamgriddb.com";

/** What `dir` holds, when it is one of these; `null` when it is one that has nothing to start yet. */
export function known(dir: string): Known | null | undefined {
  const start = longshot(dir);
  return (
    start && {
      title: "The Legend of Zelda: Ocarina of Time",
      console: "Switch 2",
      facts: { developer: "Nintendo EPD", publisher: "Nintendo", genres: ["Action-adventure"], players: 1 },
      sgdb: "5532594",
      art: {
        portrait: `${CDN}/grid/2644a3967c43b879d262ec0d06de3801.png`,
        hero: `${CDN}/hero/935c2b9041e0a7dad499e2b7bd0ee546.png`,
        logo: `${CDN}/logo/b0193de7b34f7a21669f60a421e8f904.png`,
      },
      start,
    }
  );
}

/** What a start from the TV sets for Longshot, for that start alone: its `--set` leaves the player's own settings as they are. One it does
 *  not know, in another version, is left out by it.
 *
 *  The stream is the TV's own size and HDR10. The game stays at the 60 frames it is made for. Made-up frames would add delay; Reflex takes
 *  some away. The TV has already taken the sticks' dead zone, and a program that gets in front must not leave the pad, the sound or the game
 *  standing.
 *
 *  The picture is what an RTX 3080 and an i7-12700K hold without a late frame while they stream (the game's own benchmark, 2026-12-23, locked
 *  at 60, Windows on High performance): drawn at 83 % with DLSS to 4K, the longest frame of its three places took 19.8 ms. At 92 % some come
 *  late. Ray tracing, even the least of it, and DLSS's second transformer take more than the card has left (docs/lumagame/pc-setup.md).
 *
 *  A choice is its place in the list: v4.3.0's renderer reads the names too, its own mods (the HDR's tone among them) do not. */
const FOR_THE_TV = [
  "system/graphics:fullscreen=1",
  "system/graphics:fullscreen_mode=1", // Borderless
  "system/graphics:output_res=3840x2160",
  "system/graphics:resolution=83%",
  "system/detail:view_distance_preset=5", // Ultra
  "system/shadows:shadow_resolution=3", // Highest
  "system/graphics:vsync=0", // Auto: no wait and no tearing
  "system/graphics:frame_rate_cap=2", // 60, the console's
  "system/graphics:frame_generation=0", // Off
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

/** One `--set=` takes several, with a comma between them. Punktfunk hands a program 32 arguments of 256 characters at most. */
const forTheTv = (): string[] => {
  const args: string[] = [];
  for (const set of FOR_THE_TV) {
    const last = args.at(-1);
    if (last && last.length + set.length < 256) args[args.length - 1] = `${last},${set}`;
    else args.push(`--set=${set}`);
  }
  return args;
};

/** Longshot (git.magicbean.dev/MagicBeanDev/Longshot) builds the game once per installed version. Its guide allows one way to start it:
 *  `Longshot.exe` of the version with the player's profile. `longshot-game.exe` refuses alone, and `LongshotLauncher.exe` stops at its
 *  own window. The launcher's updates add a version folder, so the newest built one is looked for each time. */
function longshot(dir: string): Start | null | undefined {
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
    env: tools ? [`LONGSHOT_CACHE=${tools}`, "RX_VK_LOAD=create"] : [],
    program: path.join(version, "Longshot.exe"),
    args: [...(profile ? ["--profile", path.join(data, "profiles", String(profile))] : []), ...forTheTv()],
  };
}

const changed = (at: string): number => fs.statSync(at, { throwIfNoEntry: false })?.mtimeMs ?? 0;
