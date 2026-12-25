import { afterEach, beforeEach, expect, test } from "bun:test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import zlib from "node:zlib";
import { Answers, look } from "./about.ts";
import { games, programOf, titleOf } from "./folder.ts";
import { programIcon } from "./icon.ts";

let root: string;
beforeEach(() => {
  root = fs.mkdtempSync(path.join(os.tmpdir(), "own-games-"));
});
afterEach(() => fs.rmSync(root, { recursive: true, force: true }));

function put(file: string, bytes: number | string | Buffer = 10): string {
  const at = path.join(root, file);
  fs.mkdirSync(path.dirname(at), { recursive: true });
  fs.writeFileSync(at, typeof bytes === "number" ? Buffer.alloc(bytes) : bytes);
  return at;
}
const listed = () => games(root).games.map(({ game }) => `${game.platform} | ${game.title}`).sort();

test("a console's folder holds its games, any other folder is a PC game, and a store's own are left to its plugin", () => {
  put("Switch 2/The Legend of Zelda - Ocarina of Time (Recompiled v1.2)/oot.exe");
  put("n64/Star Fox 64/Starfox64.exe");
  put("My games/Bouncer/Bouncer.exe");
  put("Braid/braid.exe");
  put("Ports/Doom/doom.exe");
  put("Ports/Quake/quake.exe");
  put("SteamLibrary/steamapps/common/Hades/Hades.exe");
  put("Epic Games/Fez/Fez.exe");
  put("GOG game/game.exe");
  put("GOG game/goggame-123.info");
  put("Manuals/readme.txt");
  expect(listed()).toEqual([
    "Nintendo 64 | Star Fox 64",
    "PC | Bouncer",
    "PC | Braid",
    "PC | Doom",
    "PC | Quake",
    "Switch 2 | The Legend of Zelda: Ocarina of Time",
  ]);
  expect(games(root).without).toEqual([path.join(root, "Manuals")]);
});

test("the owner's own work is looked up nowhere", () => {
  put("My games/Runner/Runner.exe");
  put("PC/Celeste/Celeste.exe");
  const [celeste, runner] = games(root).games.sort((a, b) => a.game.title.localeCompare(b.game.title));
  expect([celeste!.lookUp, celeste!.game.ids]).toEqual([{ name: "Celeste", since: 0 }, undefined]);
  expect([runner!.lookUp, runner!.game.ids]).toEqual([undefined, { sgdb: "0" }]);
});

test("with a list, nothing else in the folder is shown", () => {
  put("Switch 2/OOT Recompiled/oot.exe");
  put("Switch 2/TOTK/totk.exe");
  put("PC/Celeste/Celeste.exe");
  const ids = (...only: string[]) => games(root, only).games.map(({ game }) => game.title).sort();
  expect(ids("Switch 2\\OOT Recompiled")).toEqual(["OOT Recompiled"]);
  expect(ids("Switch 2/")).toEqual(["OOT Recompiled", "TOTK"]);
  expect(ids()).toHaveLength(3);
});

test("Longshot is listed as the game it is and started the one way its guide allows", () => {
  const dir = "Switch 2/OOT Recompiled";
  const version = (name: string, day: number) => {
    put(`${dir}/Longshot/data/versions/${name}/Longshot.exe`);
    const game = put(`${dir}/Longshot/data/versions/${name}/builds/default/longshot-game.exe`, 9000);
    fs.utimesSync(game, new Date(), new Date(2026, 11, day));
    return path.join(root, dir, "Longshot/data/versions", name);
  };
  put(`${dir}/LongshotLauncher-v2.3.0-windows-x64.exe`, 9000);
  put(`${dir}/Longshot/cache/tools/bin/clang.exe`, 9000);
  expect(games(root)).toEqual({ games: [], without: [path.join(root, dir)] });

  version("v4.1.0", 1);
  const newest = version("v4.3.0", 20);
  version("v4.2.0", 18);
  put(`${dir}/Longshot/data/versions/v4.4.0/Longshot.exe`);
  version(".v4.5.0", 28); // being made by the app on the PC, or set aside by its Undo
  const other = path.dirname(put(`${dir}/Longshot/data/profiles/p-12345678/profile.json`));
  const profile = path.dirname(put(`${dir}/Longshot/data/profiles/default/profile.json`));
  fs.utimesSync(put(`${dir}/Longshot/data/profiles/default/settings/settings.toml`), new Date(), new Date(Date.now() + 5000));
  put(`${dir}/Longshot/data/launcher-settings.json`, JSON.stringify({ currentProfile: "p-12345678" }));
  expect(games(root).games[0]!.game.start).toContain(other);
  // The launcher installed for one account keeps its settings there, out of reach; then the profile used last is the player's.
  fs.rmSync(path.join(root, dir, "Longshot/data/launcher-settings.json"));
  const { game, lookUp } = games(root).games[0]!;
  expect([game.title, game.platform, game.ids]).toEqual(["The Legend of Zelda: Ocarina of Time", "Switch 2", { sgdb: "5532594" }]);
  expect(lookUp).toEqual({ name: "The Legend of Zelda: Ocarina of Time", since: 2025 });
  // `--profile` first: that is how Longshot knows it is to play.
  expect(game.start.slice(0, 4)).toEqual([`LUMAGAME_ID=own-games:${game.id}`, path.join(newest, "Longshot.exe"), "--profile", profile]);
  // Where its launcher keeps the graphics programs it made ready, once it did.
  put(`${dir}/Longshot/cache/longshot-builder/shaders/made`);
  const [prepared] = games(root).games;
  expect(prepared!.game.start.slice(1, 4)).toEqual([
    `LONGSHOT_CACHE=${path.join(root, dir, "Longshot/cache/longshot-builder")}`,
    "RX_VK_LOAD=create",
    path.join(newest, "Longshot.exe"),
  ]);
  const sets = game.start.slice(4);
  expect(sets.every((set) => /^--set=system\/[^,]+(,system\/[^,]+)*$/.test(set))).toBe(true);
  expect(sets.join()).toContain("system/graphics:output_res=3840x2160");
  // Punktfunk hands a program at most 32, each of at most 256 characters.
  expect([game.start.length <= 32, ...game.start.map((word) => word.length <= 256)]).not.toContain(false);
  expect([game.developer, game.genres, game.players]).toEqual(["Nintendo EPD", ["Action-adventure"], 1]);
  expect(Object.keys(game.art)).toEqual(["portrait", "hero", "logo"]);

  // Without the launcher: the version is the folder itself, and it finds the profile inside by itself.
  put("Switch 2/Alone/Longshot.exe");
  put("Switch 2/Alone/builds/default/longshot-game.exe");
  const alone = games(root, ["Switch 2/Alone"]).games[0]!.game;
  expect(alone.start[1]).toBe(path.join(root, "Switch 2/Alone/Longshot.exe"));
  expect(alone.start).not.toContain("--profile");
});

test("Longshot is listed once for each way to play it, two of them only with Nvidia's files at hand", () => {
  put("Switch 2/Alone/Longshot.exe");
  put("Switch 2/Alone/builds/default/longshot-game.exe");
  const files = path.dirname(put("streamline/sl.interposer.dll"));
  expect(games(root, ["Switch 2/Alone"]).games.map(({ game }) => game.title)).toEqual(["The Legend of Zelda: Ocarina of Time", "Zelda quick"]);
  const [sharp, quick, smooth, traced] = games(root, ["Switch 2/Alone"], files).games.map(({ game }) => game);
  expect([quick!.id, smooth!.id, traced!.id]).toEqual([`${sharp!.id}-quick`, `${sharp!.id}-120`, `${sharp!.id}-rt`]);
  expect(quick!.start.slice(1, 3)).toEqual(["HOS_FPS_MAX=90", sharp!.start[1]!]);
  expect([smooth!.title, traced!.title]).toEqual(["Zelda 120 fps", "Zelda ray tracing"]);
  expect([sharp, quick, smooth, traced].map((way) => way!.start.join().match(/:frame_generation=(\d)/)![1])).toEqual(["0", "0", "2", "2"]);
  for (const way of [smooth, traced]) {
    // The size it is drawn at is one game's, whichever way it is played.
    expect(way!.start.slice(0, 2)).toEqual(sharp!.start.slice(0, 2));
    expect([way!.start.length <= 32, ...way!.start.map((word) => word.length <= 256)]).not.toContain(false);
    expect(way!.start.slice(2).every((set) => /^--set=system\/[^,]+(,system\/[^,]+)*$/.test(set))).toBe(true);
  }
});

test("the program is the game, not what came with it", () => {
  const game = put("A/Zelda64Recompiled.exe", 500);
  put("A/UnityCrashHandler64.exe", 900);
  put("A/unins000.exe", 900);
  put("A/vc_redist.x64.exe", 9000);
  expect(programOf(path.join(root, "A"))).toBe(game);
  const deep = put("B/Game/Binaries/Win64/B-Win64-Shipping.exe");
  put("B/Engine/Extras/Redist/en-us/UEPrereqSetup_x64.exe", 9000);
  expect(programOf(path.join(root, "B"))).toBe(deep);
  put("Bouncer/helper.exe", 9000);
  const named = put("Bouncer/bouncer.exe", 10);
  expect(programOf(path.join(root, "Bouncer"))).toBe(named);
});

test("a folder's name becomes the title", () => {
  expect(titleOf("The Legend of Zelda - Ocarina of Time [USA]")).toBe("The Legend of Zelda: Ocarina of Time");
  expect(titleOf("Super_Metroid v1.0.3")).toBe("Super Metroid");
  expect(titleOf("Half-Life 2")).toBe("Half-Life 2");
  expect(titleOf("(untitled)")).toBe("(untitled)");
});

test("game.json says what the folder cannot, and starts nothing outside it", () => {
  const dir = path.join(root, "PC", "Tool");
  put("PC/Tool/bin/run.exe");
  put("PC/Tool/game.json", JSON.stringify({ title: "My Tool", program: "bin/run.exe", arguments: ["--full", "1"], year: 2026, console: "Arcade" }));
  expect(games(root).games[0]!.game).toMatchObject({
    title: "My Tool", platform: "Arcade", release_year: 2026, start: [expect.stringMatching(/^LUMAGAME_ID=own-games:mytool-/), path.join(dir, "bin", "run.exe"), "--full", "1"],
  });
  put("PC/Tool/game.json", JSON.stringify({ program: "../../evil.exe" }));
  put("evil.exe");
  expect(games(root).games).toEqual([]);
});

test("pictures come from the folder, the newest of a kind", () => {
  put("PC/Fez/fez.exe");
  put("PC/Fez/cover.png");
  const newer = put("PC/Fez/cover new.jpg");
  fs.utimesSync(newer, new Date(), new Date(Date.now() + 5000));
  put("PC/Fez/Background.webp");
  const { art } = games(root).games[0]!.game;
  expect(art!.portrait).toEndWith("/cover%20new.jpg");
  expect(art!.hero).toEndWith("/Background.webp");
  expect(art!.logo).toBeUndefined();
});

test("a game keeps its id while its folder keeps its place", () => {
  put("PC/Fez/fez.exe");
  const id = () => games(root).games[0]!.game.id;
  const before = id();
  put("PC/Fez/data/fez-launcher.exe");
  expect(id()).toBe(before);
});

/** A program with one group of icons: `pictures` by side, each a PNG or an icon's bitmap. */
function programWith(icons: { side: number; bytes: Buffer }[]): Buffer {
  const base = 0x1000;
  const at = 0x400;
  const resources = Buffer.alloc(64 * 1024);
  const table = (pos: number, rows: [number, number][]) => {
    resources.writeUInt16LE(rows.length, pos + 14);
    rows.forEach(([id, to], i) => {
      resources.writeUInt32LE(id, pos + 16 + i * 8);
      resources.writeUInt32LE(to, pos + 20 + i * 8);
    });
  };
  const dir = 0x80000000;
  let free = 0x1000;
  let next = 0x200;
  const leaf = (bytes: Buffer) => {
    const [language, entry] = [next, next + 24];
    next += 48;
    table(language, [[1033, entry]]);
    resources.writeUInt32LE(base + free, entry);
    resources.writeUInt32LE(bytes.length, entry + 4);
    bytes.copy(resources, free);
    free += bytes.length + 8;
    return language + dir;
  };
  const group = Buffer.alloc(6 + icons.length * 14);
  group.writeUInt16LE(1, 2);
  group.writeUInt16LE(icons.length, 4);
  icons.forEach(({ side }, i) => {
    group[6 + i * 14] = side % 256;
    group.writeUInt16LE(32, 6 + i * 14 + 6);
    group.writeUInt16LE(i + 1, 6 + i * 14 + 12);
  });
  table(0, [[3, 0x40 + dir], [14, 0x100 + dir]]);
  table(0x40, icons.map(({ bytes }, i) => [i + 1, leaf(bytes)]));
  table(0x100, [[1, leaf(group)]]);
  const head = Buffer.alloc(at);
  head.write("MZ", 0, "latin1");
  head.writeUInt32LE(0x80, 0x3c);
  head.write("PE\0\0", 0x80, "latin1");
  head.writeUInt16LE(1, 0x86);
  head.writeUInt16LE(240, 0x94);
  head.writeUInt16LE(0x20b, 0x98);
  head.writeUInt32LE(base, 0x98 + 112 + 16);
  const section = 0x98 + 240;
  head.writeUInt32LE(resources.length, section + 8);
  head.writeUInt32LE(base, section + 12);
  head.writeUInt32LE(resources.length, section + 16);
  head.writeUInt32LE(at, section + 20);
  return Buffer.concat([head, resources]);
}
/** A bitmap of one colour (blue, green, red, alpha) as an icon stores it. */
function bitmap(side: number, colour: number[]): Buffer {
  const head = Buffer.alloc(40);
  head.writeUInt32LE(40, 0);
  head.writeInt32LE(side, 4);
  head.writeInt32LE(side * 2, 8);
  head.writeUInt16LE(32, 14);
  return Buffer.concat([head, Buffer.alloc(side * side * 4, Buffer.from(colour)), Buffer.alloc(side * 4)]);
}

test("the largest icon of a program comes out as a picture", () => {
  const png = Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), Buffer.from("a large one")]);
  const both = put("both.exe", programWith([{ side: 32, bytes: bitmap(32, [1, 2, 3, 4]) }, { side: 256, bytes: png }]));
  expect(programIcon(both)).toEqual(png);

  const small = programIcon(put("small.exe", programWith([{ side: 48, bytes: bitmap(48, [10, 20, 30, 0]) }])))!;
  expect([small.readUInt32BE(16), small.readUInt32BE(20)]).toEqual([48, 48]);
  const body = small.subarray(33 + 8, 33 + 8 + small.readUInt32BE(33));
  expect([...zlib.inflateSync(body).subarray(0, 5)]).toEqual([0, 30, 20, 10, 255]);

  expect(programIcon(put("none.exe", "MZ and nothing more"))).toBeUndefined();
});

interface Page {
  key: string;
  title: string;
  description: string;
}
const page = (key: string, title: string, description: string): Page => ({ key, title, description });
/** Wikipedia with `pages`, counting what it is asked. */
function wiki(pages: Page[]) {
  const asked: string[] = [];
  const ask = async (url: string) => {
    asked.push(url);
    return Response.json(url.includes("/search/") ? { pages } : { extract: "A game." });
  };
  return { ask, asked };
}

test("a game is found by its name and never by a similar one", async () => {
  const zelda = page("Ocarina", "The Legend of Zelda: Ocarina of Time", "1998 video game");
  const remake = page("Remake", "The Legend of Zelda: Ocarina of Time (2026 video game)", "2026 video game remake");
  expect((await look("The Legend of Zelda: Ocarina of Time", 2025, wiki([zelda, remake]).ask))?.release_year).toBe(2026);
  expect((await look("The Legend of Zelda: Ocarina of Time", 1996, wiki([zelda, remake]).ask))?.release_year).toBe(1998);
  expect(await look("The Legend of Zelda Ocarina of Time", 2025, wiki([zelda]).ask)).toEqual({
    title: "The Legend of Zelda: Ocarina of Time",
    description: "A game.\n\nFrom Wikipedia.",
    release_year: 1998,
  });
  expect((await look("The Legend of Zelda: Ocarina of Time Recompiled", 0, wiki([zelda]).ask))?.title).toBeUndefined();
  expect(await look("Celeste", 0, wiki([page("Celeste", "Celeste", "Female given name"), page("C", "Celeste (video game)", "2018 video game")]).ask)).toMatchObject({ title: "Celeste", release_year: 2018 });
  expect(await look("Runner", 0, wiki([page("B", "Bit.Trip Runner", "2010 video game")]).ask)).toBeNull();
  expect(await look("Fez", 0, async () => new Response("", { status: 503 }))).toBeUndefined();
});

test("an answer is kept, a failure is not", async () => {
  const { ask, asked } = wiki([page("Fez", "Fez (video game)", "2012 video game")]);
  await new Answers(root, async () => new Response("", { status: 503 })).about("Fez", 0);
  expect((await new Answers(root, ask).about("Fez", 0))?.release_year).toBe(2012);
  const before = asked.length;
  expect((await new Answers(root, ask).about("Fez", 0))?.release_year).toBe(2012);
  expect(asked.length).toBe(before);
});
