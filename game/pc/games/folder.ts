// The games folder: a folder a game, in folders named after consoles (docs/lumagame/pc-setup.md, "Games without a store").
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { folders, json, list } from "./files.ts";
import type { Game } from "./game.ts";
import { programIcon } from "./icon.ts";
import { type Start, known } from "./known.ts";

/** What the TV calls a console, the year of its first games, then the other names its folder may have. SteamGridDB's plugin knows the
 *  names too. The year tells a remake from the game it remakes. */
const CONSOLES: [string, number, ...string[]][] = [
  ["PC", 0, "windows", "pcgames"],
  ["Switch 2", 2025, "nintendoswitch2", "ns2"],
  ["Switch", 2017, "nintendoswitch", "nsw"],
  ["Wii U", 2012, "nintendowiiu"],
  ["Wii", 2006, "nintendowii"],
  ["GameCube", 2001, "nintendogamecube", "ngc", "gc"],
  ["Nintendo 64", 1996, "n64"],
  ["SNES", 1990, "supernintendo", "superfamicom"],
  ["NES", 1983, "nintendoentertainmentsystem", "famicom"],
  ["Nintendo 3DS", 2011, "3ds"],
  ["Nintendo DS", 2004, "nds", "ds"],
  ["Game Boy Advance", 2001, "gba"],
  ["Game Boy Color", 1998, "gbc"],
  ["Game Boy", 1989, "gb"],
  ["PlayStation 5", 2020, "ps5"],
  ["PlayStation 4", 2013, "ps4"],
  ["PlayStation 3", 2006, "ps3"],
  ["PlayStation 2", 2000, "ps2"],
  ["PlayStation", 1994, "playstation1", "ps1", "psx"],
  ["PlayStation Vita", 2011, "psvita", "vita"],
  ["PSP", 2004, "playstationportable"],
  ["Xbox Series X", 2020, "xboxseries", "xboxseriesxs"],
  ["Xbox One", 2013],
  ["Xbox 360", 2005, "x360"],
  ["Xbox", 2001, "xboxoriginal"],
  ["Genesis", 1988, "segagenesis", "megadrive", "segamegadrive"],
  ["Saturn", 1994, "segasaturn"],
  ["Dreamcast", 1998, "segadreamcast"],
  ["Arcade", 0],
];
/** The owner's own work. Nothing is looked up for it: a stranger's game may have the same name. */
const OWN = ["mygames", "homemade"];
/** What a store leaves in a folder it installed into, and the folders stores keep games in. Their own plugins list those. */
const STORE_MARKS = /^(steamapps|\.egstore|\.build\.info|\.itch|fuel\.json|goggame-\d+\.(info|id))$/i;
const STORE_FOLDERS =
  /^(steam|steamlibrary|epicgames|gog|goggames|goggalaxy|xboxgames|windowsapps|eagames|battlenet|riotgames|rockstargames|amazongames|ubisoft\w*)$/;
/** Programs that come with a game and are not it. */
const NOT_THE_GAME =
  /^(unins|setup|install|update|patch|crash|report|vc_?redist|dxsetup|dxwebsetup|dotnet|oalinst|ue4prereq|ueprereq|unitycrash|7z|ffmpeg|python|notification_helper)|(setup|installer|uninstall(er)?|crash_?(handler|reporter|pad_handler)\w*|updater|config(urator)?|settings|server|editor|extractor)$/i;
const NOT_ITS_FOLDER = /^(\..*|_?commonredist|_?redist(ributables)?|directx|support|tools?|jre|java|node_modules|engine|saves?|logs?|cache)$/i;
const PICTURES = { portrait: /^(cover|poster)/i, hero: /^(background|hero)/i, logo: /^logo/i } as const;
/** Punktfunk takes at most 16 MB for the whole list, and a program's icon is the only picture sent inside it. */
const ICON_BYTES = 256 * 1024;
const DEEPEST = 4;

export interface Found {
  game: Game;
  /** What to look the game up by, for what its folder does not say: its name, and the year its console's games begin. */
  lookUp?: { name: string; since: number };
  /** Another way to play the game before it, which keeps the name it has here. */
  way?: boolean;
}
/** `game.json` in a game's folder: whatever the folder cannot tell. */
export interface Note {
  title?: string;
  program?: string;
  arguments?: string[];
  console?: string;
  description?: string;
  developer?: string;
  publisher?: string;
  year?: number;
  genres?: string[];
  players?: number;
}

/** A name with nothing but its letters and digits, for comparing two spellings. */
export const squash = (name: string): string =>
  name.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replace(/[^a-z0-9]+/g, "");

/** The title a folder's name stands for: no "(USA)" or "[v1.2]" or version, and the colon Windows allows in no name. */
export const titleOf = (folder: string): string =>
  folder
    .replace(/_/g, " ")
    .replace(/\s*[([][^)\]]*[)\]]/g, "")
    .replace(/\s+v?\d+(\.\d+)+$/i, "")
    .replace(/\s+-\s+/, ": ")
    .trim() || folder;

const programsIn = (dir: string): string[] =>
  list(dir)
    .filter((e) => !e.isDirectory() && /\.exe$/i.test(e.name) && !NOT_THE_GAME.test(e.name.slice(0, -4)))
    .map((e) => path.join(dir, e.name));

/** The program that is the game: one of the highest up, there the one named like its folder, else the largest. */
export function programOf(dir: string): string | undefined {
  const name = squash(titleOf(path.basename(dir)));
  const alike = (file: string) => {
    const own = squash(path.basename(file).slice(0, -4));
    return own.length > 2 && (name.includes(own) || own.includes(name));
  };
  const size = (file: string) => fs.statSync(file, { throwIfNoEntry: false })?.size ?? 0;
  let level = [dir];
  for (let depth = 0; depth <= DEEPEST && level.length > 0; depth++) {
    const here = level.flatMap(programsIn);
    if (here.length > 0) return here.sort((a, b) => Number(alike(b)) - Number(alike(a)) || size(b) - size(a))[0];
    level = level.flatMap((d) => folders(d).filter((f) => !NOT_ITS_FOLDER.test(f)).map((f) => path.join(d, f)));
  }
}

function pictures(dir: string): Partial<Record<keyof typeof PICTURES, string>> {
  const found = list(dir)
    .filter((e) => /\.(png|jpe?g|webp)$/i.test(e.name))
    .map((e) => ({ name: e.name, at: fs.statSync(path.join(dir, e.name), { throwIfNoEntry: false })?.mtimeMs ?? 0 }))
    // The newest: Punktfunk and the TV keep a picture by its name, so a new one comes under a new name.
    .sort((a, b) => b.at - a.at);
  const art: Partial<Record<keyof typeof PICTURES, string>> = {};
  for (const [kind, named] of Object.entries(PICTURES) as [keyof typeof PICTURES, RegExp][]) {
    const file = found.find((f) => named.test(f.name));
    if (file) art[kind] = pathToFileURL(path.join(dir, file.name)).href;
  }
  return art;
}

function iconOf(dir: string, program: string): string | undefined {
  const own = path.join(dir, "icon.png");
  const png = fs.existsSync(own) ? fs.readFileSync(own) : programIcon(program);
  return png && png.length <= ICON_BYTES ? `data:image/png;base64,${png.toString("base64")}` : undefined;
}

function startOf(dir: string, said: Note): Start | undefined {
  const named = said.program && path.resolve(dir, said.program);
  if (named && !(named.startsWith(dir + path.sep) && fs.existsSync(named))) return;
  const program = named || programOf(dir);
  return program ? { program, args: (said.arguments ?? []).map(String) } : undefined;
}

/** The game in a folder, and behind it the other ways to play it. */
function gamesIn(root: string, dir: string, shelf: string, own: boolean, streamline?: string): Found[] {
  const note: Note = json(path.join(dir, "game.json"));
  const special = note.program ? undefined : known(dir, streamline);
  const said: Note = { ...special?.facts, ...note };
  const start = special === undefined ? startOf(dir, said) : special?.start;
  if (!start) return [];
  const where = relative(root, dir);
  const title = said.title || special?.title || titleOf(path.basename(dir));
  const platform = said.console || special?.console || shelf;
  const icon = iconOf(dir, start.program);
  // An id SteamGridDB has no game under keeps its plugin from searching by name.
  const sgdb = own ? "0" : special?.sgdb;
  const id = `${squash(title).slice(0, 40)}-${createHash("sha256").update(where).digest("hex").slice(0, 8)}`;
  const found: Found = {
    game: {
      id,
      title,
      platform,
      // The TV takes the icon from `header`, which it uses for nothing else (`convert` in game/engines/punktfunk/src/library.rs).
      art: { ...special?.art, ...pictures(dir), ...(icon && { header: icon }) },
      start: words(id, start),
      ...(sgdb && { ids: { sgdb } }),
      ...(said.description && { description: said.description }),
      ...(said.developer && { developer: said.developer }),
      ...(said.publisher && { publisher: said.publisher }),
      ...(said.year && { release_year: said.year }),
      ...(said.genres && { genres: said.genres }),
      ...(said.players && { players: said.players }),
    },
    ...(!own && !said.description && { lookUp: { name: title, since: CONSOLES.find(([shown]) => shown === platform)?.[1] ?? 0 } }),
  };
  const ways = (special?.ways ?? []).map((way) => ({ ...found, way: true, game: { ...found.game, id: `${id}-${way.id}`, title: way.title, start: words(id, way.start) } }));
  return [found, ...ways];
}

/** `LUMAGAME_ID` tells what starts the game (../play.cs) which one of the TV's list it is. */
const words = (id: string, start: Start): string[] => [`LUMAGAME_ID=own-games:${id}`, ...(start.env ?? []), start.program, ...start.args];

/** Where a folder is in the games folder, spelled one way. */
const relative = (root: string, dir: string): string => path.relative(root, dir).split(path.sep).join("/").toLowerCase();

/** The folders to read: `only`, which are in `root`, or all of it. */
export const opened = (root: string, only: readonly string[]): string[] =>
  only.length > 0 ? only.map((folder) => path.resolve(root, folder.replaceAll("\\", "/"))) : [root];

/** Every game in the [`opened`] folders, and the folders no program was found in. A folder with a console's name holds that console's games;
 *  any other is a PC game, or holds several when only the folders inside it have programs. */
export function games(root: string, only: readonly string[] = [], streamline?: string): { games: Found[]; without: string[] } {
  const found: Found[] = [];
  const without: string[] = [];
  const add = (dir: string, shelf: string, own = false) => {
    if (list(dir).some((e) => STORE_MARKS.test(e.name))) return;
    const its = gamesIn(root, dir, shelf, own, streamline);
    if (its.length > 0) found.push(...its);
    else without.push(dir);
  };
  const dirs = opened(root, only).flatMap((dir) => (dir === root ? folders(root).map((name) => path.join(root, name)) : [dir]));
  for (const dir of dirs) {
    const [first, ...deeper] = path.relative(root, dir).split(path.sep);
    const key = squash(first!);
    const own = OWN.includes(key);
    const shelf = own ? "PC" : CONSOLES.find(([shown, , ...also]) => squash(shown) === key || also.includes(key))?.[0];
    if (deeper.length > 0) {
      add(dir, shelf ?? "PC", own);
      continue;
    }
    if (!shelf && STORE_FOLDERS.test(key)) continue;
    const several = shelf || (programsIn(dir).length === 0 && folders(dir).filter((f) => programsIn(path.join(dir, f)).length > 0).length > 1);
    if (several) for (const game of folders(dir)) add(path.join(dir, game), shelf ?? "PC", own);
    else add(dir, "PC");
  }
  return { games: found, without };
}
