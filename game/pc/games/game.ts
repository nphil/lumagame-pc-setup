/** A game on this PC: what it is, and the words that start it. No streaming program has a say in this; what is in ../punktfunk turns it into an
 *  entry of the one in use. */
export interface Game {
  /** The same for as long as the game is on the PC. */
  id: string;
  title: string;
  platform: string;
  /** What `play.exe play` takes (../play.cs): `NAME=value` for the game's surroundings, its program and arguments, or `steam …`. */
  start: string[];
  art: Partial<Record<"portrait" | "hero" | "logo" | "header", string>>;
  /** The game at SteamGridDB. */
  ids?: { sgdb: string };
  description?: string;
  developer?: string;
  publisher?: string;
  release_year?: number;
  genres?: string[];
  players?: number;
}
