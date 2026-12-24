import type { ProviderEntry } from "@punktfunk/plugin-kit";
import type { Game } from "./games/game.ts";

/** A game as Punktfunk lists it. It starts what stands beside every game, as `exec` in the package.json files says, and knows the game only by
 *  that: what it would look for itself is what started after its own command, which a game that was open already did not. */
export const entry = ({ id, start, ...about }: Game): ProviderEntry => ({
  external_id: id,
  ...about,
  launch: { kind: "exec", value: "play", args: start.map((value) => ({ name: "args", value })) },
  detect: { exe: "C:\\ProgramData\\LumaGame\\play.exe" },
});
