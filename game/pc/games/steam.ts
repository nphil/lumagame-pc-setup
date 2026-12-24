// The games Steam has on this PC. It keeps a note of each in the library it is in, and a list of the libraries, all as text: "name" "value".
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { list } from "./files.ts";
import type { Game } from "./game.ts";
import { smooth } from "./smooth.ts";
import type { Said, Shop } from "./store.ts";

/** What Steam keeps among the games and is none. */
const TOOLS = /^(steamworks common|steam linux runtime|steamvr|proton)/i;
/** Lossless Scaling, which is there for the games. */
const SMOOTH = 993090;
/** The end of a picture's name, of those the player chose for a game in Steam. */
const CHOSEN = { portrait: "p", hero: "_hero", logo: "_logo", header: "" } as const;

function text(file: string): string {
  try {
    return fs.readFileSync(file, "utf8");
  } catch {
    return "";
  }
}
const values = (note: string, name: string): string[] =>
  [...note.matchAll(new RegExp(`"${name}"\\s+"((?:[^"\\\\]|\\\\.)*)"`, "gi"))].map((found) => found[1]!.replace(/\\(.)/g, "$1"));

/** Where Steam keeps games, on every drive. */
export const libraries = (steam: string): string[] =>
  [...new Set([steam, ...values(text(path.join(steam, "steamapps", "libraryfolders.vdf")), "path")].map((dir) => path.resolve(dir)))].map((dir) =>
    path.join(dir, "steamapps"),
  );

/** What Steam keeps for each account that signed in to it here. */
export const accounts = (steam: string): string[] => list(path.join(steam, "userdata")).map((account) => path.join(steam, "userdata", account.name, "config"));

/** Where the player's own collections of games are. */
export const collections = (account: string): string => path.join(account, "cloudstorage");

/** The numbers of the games the player hides in Steam: one of the collections its cloud keeps, as text inside a text. */
function hidden(account: string): number[] {
  try {
    const kept = JSON.parse(text(path.join(collections(account), "cloud-storage-namespace-1.json"))) as [string, { value?: string }][];
    const { added } = JSON.parse(kept.find(([name]) => name === "user-collections.hidden")![1].value!) as { added: number[] };
    return added.map((number) => number >>> 0);
  } catch {
    return [];
  }
}

interface Added {
  number: number;
  title: string;
  folder: string;
}
/** What the player added to Steam by hand. That note is no text, but holds each name before its value all the same. */
function byHand(account: string): Added[] {
  let note = "";
  try {
    note = fs.readFileSync(path.join(account, "shortcuts.vdf"), "latin1");
  } catch {}
  const one = /\x02appid\0([\s\S]{4})\x01appname\0([^\0]*)\0\x01exe\0([^\0]*)\0[\s\S]*?\x02ishidden\0([\s\S]{4})/gi;
  return [...note.matchAll(one)].flatMap(([, number, name, program, away]) => {
    const title = Buffer.from(name!, "latin1").toString("utf8");
    const at = Buffer.from(program!, "latin1").toString("utf8").trim();
    const exe = /^"([^"]+)"/.exec(at)?.[1] ?? at;
    // Longshot's launcher adds itself and each of its versions, which the games folder has under the game's name.
    if (away !== "\0\0\0\0" || !title || !exe || /^longshot/i.test(title)) return [];
    return [{ number: Buffer.from(number!, "latin1").readUInt32LE(), title, folder: path.win32.dirname(exe) }];
  });
}

/** Steam's games, and what was added to it. */
export async function games(steam: string, shop: Pick<Shop, "about">): Promise<Game[]> {
  const players = accounts(steam);
  const away = new Set(players.flatMap(hidden));
  const found = new Map<number, Game>();
  // `start` is what play.cs says a game of Steam's is started with. Only what the shop calls a game for one player may stand still.
  const add = ({ number, title, folder }: Added, startsBy: string, { alone, noGame, art, ...facts }: Said) => {
    if (noGame || away.has(number) || found.has(number)) return;
    const pictures = { ...art };
    for (const [kind, end] of Object.entries(CHOSEN) as [keyof typeof CHOSEN, string][]) {
      const chosen = players.flatMap((player) => ["png", "jpg"].map((type) => path.join(player, "grid", `${number}${end}.${type}`))).find((file) => fs.existsSync(file));
      if (chosen) pictures[kind] = pathToFileURL(chosen).href;
    }
    found.set(number, { id: String(number), title, platform: "PC", start: ["steam", startsBy, alone ? "single" : "online", folder], art: pictures, ...facts });
  };

  const installed = libraries(steam).flatMap((library) =>
    list(library).filter((file) => /^appmanifest_\d+\.acf$/.test(file.name)).flatMap((file) => {
      const note = text(path.join(library, file.name));
      const [number, title, folder] = ["appid", "name", "installdir"].map((name) => values(note, name)[0]);
      if (!Number(number) || !title || !folder || /[\\/]/.test(folder) || TOOLS.test(title)) return [];
      return [{ number: Number(number), title, folder: path.join(library, "common", folder) }];
    }),
  );
  // A folder lists its files in any order, and the TV is told of every change of the list.
  installed.sort((a, b) => a.number - b.number);
  const maker = installed.findIndex((game) => game.number === SMOOTH);
  const [scaling] = maker < 0 ? [] : installed.splice(maker, 1);
  const said = await shop.about(installed.map((game) => game.number));
  for (const game of installed) add(game, String(game.number), said[game.number] ?? {});
  // Steam starts these by a number of twice the length, with a mark of its own in the lower half.
  for (const game of players.flatMap(byHand)) add(game, String((BigInt(game.number) << 32n) | 0x02000000n), {});
  return smooth([...found.values()], scaling && path.join(scaling.folder, "LosslessScaling.exe"));
}
