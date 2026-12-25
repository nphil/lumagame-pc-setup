// Any game as smooth as the TV: Lossless Scaling, a program of Steam's, makes the pictures between a game's own (../smooth.cs, with what it was
// measured to do).
import type { Game } from "./game.ts";

/** Every game a second time, with as many pictures a second as the TV takes. `program` is Lossless Scaling, if the player has it. The TV has a game
 *  and its ways on one card, by the ends of their ids; what has such ways already knows by itself how to be smooth. */
export function smooth(games: Game[], program?: string): Game[] {
  if (!program) return games;
  const ids = new Set(games.map((game) => game.id));
  return games.flatMap((game) => {
    const base = game.id.replace(/-(120|rt|quick)$/, "");
    if (ids.has(`${game.id}-120`) || (base !== game.id && ids.has(base))) return [game];
    return [game, { ...game, id: `${game.id}-120`, title: `${game.title} 120 fps`, start: [`LUMAGAME_SMOOTH=${program}`, ...game.start] }];
  });
}
