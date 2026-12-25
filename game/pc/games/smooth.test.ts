import { expect, test } from "bun:test";
import type { Game } from "./game.ts";
import { smooth } from "./smooth.ts";

const game = (id: string): Game => ({ id, title: `Game ${id}`, platform: "PC", start: ["steam", id], art: {} });

test("every game is there a second time, but one that has its own ways", () => {
  const games = ["400", "zelda", "zelda-quick", "zelda-120", "zelda-rt", "drive-120"].map(game);
  expect(smooth(games)).toBe(games);
  const found = smooth(games, "D:\\It is here\\Its.exe");
  expect(found.map((one) => one.id)).toEqual(["400", "400-120", "zelda", "zelda-quick", "zelda-120", "zelda-rt", "drive-120", "drive-120-120"]);
  expect(found[1]).toEqual({ ...game("400"), id: "400-120", title: "Game 400 120 fps", start: ["LUMAGAME_SMOOTH=D:\\It is here\\Its.exe", "steam", "400"] });
});
