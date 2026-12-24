import { afterAll, beforeAll, expect, test } from "bun:test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { games } from "./steam.ts";
import { Shop, read } from "./store.ts";

let steam: string;
beforeAll(() => {
  steam = fs.mkdtempSync(path.join(os.tmpdir(), "steam-"));
  const other = path.join(steam, "other drive");
  const account = path.join(steam, "userdata", "1", "config");
  for (const dir of [path.join(steam, "steamapps"), path.join(other, "steamapps"), path.join(account, "grid"), path.join(account, "cloudstorage")]) fs.mkdirSync(dir, { recursive: true });
  const note = (dir: string, number: number, name: string, folder = name) =>
    fs.writeFileSync(path.join(dir, "steamapps", `appmanifest_${number}.acf`), `"AppState"\n{\n"appid" "${number}"\n"name" "${name}"\n"installdir" "${folder}"\n}`);
  fs.writeFileSync(path.join(steam, "steamapps", "libraryfolders.vdf"), `"libraryfolders"\n{\n"0"\n{\n"path" "${steam}"\n}\n"1"\n{\n"path" "${other}"\n}\n}`);
  note(steam, 228980, "Steamworks Common Redistributables");
  note(steam, 10, "Alone");
  note(steam, 20, "Hidden");
  note(steam, 30, "Outside", "../../outside");
  note(other, 40, "Together");
  note(other, 45, "Paint Shop");
  note(other, 50, "Not for sale any more");
  const collection = (id: string, added: number[]) => [`user-collections.${id}`, { value: JSON.stringify({ id, added, removed: [] }) }];
  fs.writeFileSync(
    path.join(account, "cloudstorage", "cloud-storage-namespace-1.json"),
    JSON.stringify([["user-collections.gone", { is_deleted: true }], collection("hidden", [20]), collection("favorite", [10])]),
  );
  const added = (number: number, name: string, exe: string) =>
    Buffer.concat([Buffer.from("\0" + "0\0\x02appid\0", "latin1"), Buffer.from(new Uint32Array([number]).buffer), Buffer.from(`\x01AppName\0${name}\0\x01Exe\0${exe}\0\x01StartDir\0\0\x02IsHidden\0\0\0\0\0\b`)]);
  fs.writeFileSync(path.join(account, "shortcuts.vdf"), Buffer.concat([Buffer.from("\0shortcuts\0"), added(3_000_000_001, "Déjà", '"D:\\Old games\\deja.exe" -full'), added(3_000_000_002, "Longshot v4", '"F:\\x\\Longshot.exe"')]));
  fs.writeFileSync(path.join(account, "grid", "40p.png"), "");
});
afterAll(() => fs.rmSync(steam, { recursive: true, force: true }));

test("Steam's games on every drive, without its tools, programs, what is hidden in Steam and what lies outside the library", async () => {
  const found = await games(steam, { about: async () => ({ 10: { alone: true, description: "One player." }, 40: { art: { hero: "https://hero" } }, 45: { noGame: true } }) });
  expect(found.map((game) => game.title)).toEqual(["Alone", "Together", "Not for sale any more", "Déjà"]);
  expect(found[0]).toEqual({
    id: "10", title: "Alone", platform: "PC", art: {}, description: "One player.",
    start: ["steam", "10", "single", path.join(steam, "steamapps", "common", "Alone")],
  });
  expect(found[1]!.art).toEqual({ hero: "https://hero", portrait: expect.stringMatching(/^file:.*40p\.png$/) });
  // What the shop does not call a game for one player goes on, and what was added by hand has the long number Steam starts it by.
  expect(found.map((game) => game.start[2])).toEqual(["single", "online", "online", "online"]);
  expect(found[3]!.start).toEqual(["steam", "12884901892328521728", "online", "D:\\Old games"]);
});

test("Lossless Scaling is no game, and makes every one of them smooth", async () => {
  const note = path.join(steam, "steamapps", "appmanifest_993090.acf");
  fs.writeFileSync(note, `"AppState"\n{\n"appid" "993090"\n"name" "Lossless Scaling"\n"installdir" "Lossless Scaling"\n}`);
  const found = await games(steam, { about: async () => ({}) });
  fs.rmSync(note);
  expect(found.map((game) => game.title)).toEqual(["Alone", "Together", "Paint Shop", "Not for sale any more", "Déjà"].flatMap((title) => [title, `${title} 120 fps`]));
  expect(found[1]!.start[0]).toBe(`LUMAGAME_SMOOTH=${path.join(steam, "steamapps", "common", "Lossless Scaling", "LosslessScaling.exe")}`);
});

const PORTAL = {
  appid: 400,
  categories: { supported_player_categoryids: [2] },
  assets: { asset_url_format: "steam/apps/400/${FILENAME}?t=1", library_capsule: "small.jpg", library_capsule_2x: "large.jpg" },
  basic_info: { short_description: " A game. ", developers: [{ name: "One" }, { name: "Two" }], publishers: [] },
  release: { steam_release_date: 1_676_052_000 },
};
test("what Steam's shop says of a game", () => {
  expect(read(PORTAL)).toEqual({
    art: { portrait: "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/400/large.jpg?t=1" },
    description: "A game.", developer: "One, Two", release_year: 2023, alone: true,
  });
  expect(read({ categories: { supported_player_categoryids: [2, 1, 38] } })).toEqual({ art: {} });
  expect(read({ type: 6 }).noGame).toBe(true);
});

test("the shop is asked once for a game, and again after it did not answer", async () => {
  const dir = path.join(steam, "state");
  let asked = 0;
  const shop = (answer: () => Response) => new Shop(dir, async () => (asked++, answer()));
  expect(await shop(() => { throw new Error("no internet"); }).about([400])).toEqual({});
  expect((await shop(() => Response.json({ response: { store_items: [PORTAL] } })).about([400]))[400]!.alone).toBe(true);
  expect((await shop(() => new Response("", { status: 500 })).about([400]))[400]!.alone).toBe(true);
  expect(asked).toBe(2);
});
