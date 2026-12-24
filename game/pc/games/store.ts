// What Steam's shop says of a game to everybody: its text, its pictures, and who can play it with whom.
import fs from "node:fs";
import path from "node:path";
import { json } from "./files.ts";
import type { Game } from "./game.ts";

export type Said = Partial<Pick<Game, "art" | "description" | "developer" | "publisher" | "release_year">> & {
  /** For one player at one screen: nobody else notices when it stands still. */
  alone?: boolean;
  /** Steam sells programs too. */
  noGame?: boolean;
};
interface Item {
  appid?: number;
  type?: number;
  categories?: { supported_player_categoryids?: number[] };
  assets?: Record<string, string | undefined>;
  basic_info?: { short_description?: string; developers?: { name?: string }[]; publishers?: { name?: string }[] };
  release?: { original_release_date?: number; steam_release_date?: number };
}
type Ask = (url: string, init: RequestInit) => Promise<Response>;

const PICTURES = "https://shared.fastly.steamstatic.com/store_item_assets/";
/** Steam's number for "Single-player" among the ways to play a game. */
const SINGLE_PLAYER = 2;
/** And for "Software" among the kinds of what it sells. */
const SOFTWARE = 6;
/** The shop takes so many games in one question. */
const AT_ONCE = 50;

export function read(item: Item): Said {
  const picture = (...names: string[]) => {
    const file = names.map((name) => item.assets?.[name]).find(Boolean);
    const where = item.assets?.asset_url_format;
    return file && where ? PICTURES + where.replace("${FILENAME}", file) : undefined;
  };
  const names = (all: { name?: string }[] = []) => all.map((one) => one.name?.trim()).filter(Boolean).join(", ") || undefined;
  const given = <T extends object>(all: T) => Object.fromEntries(Object.entries(all).filter(([, value]) => value !== undefined)) as T;
  const released = item.release?.original_release_date || item.release?.steam_release_date;
  const ways = item.categories?.supported_player_categoryids ?? [];
  return given({
    art: given({ portrait: picture("library_capsule_2x", "library_capsule"), hero: picture("library_hero"), header: picture("header") }),
    description: item.basic_info?.short_description?.trim() || undefined,
    developer: names(item.basic_info?.developers),
    publisher: names(item.basic_info?.publishers),
    release_year: released ? new Date(released * 1000).getUTCFullYear() : undefined,
    alone: (ways.length > 0 && ways.every((way) => way === SINGLE_PLAYER)) || undefined,
    noGame: item.type === SOFTWARE || undefined,
  });
}

/** The shop's answers, kept in `dir`: a game is asked for once. One it does not sell any more has an empty answer. */
export class Shop {
  private readonly file: string;
  private readonly kept: Record<string, Said>;
  constructor(
    dir: string,
    private readonly ask: Ask = fetch,
  ) {
    this.file = path.join(dir, "shop.json");
    this.kept = json(this.file) as Record<string, Said>;
  }

  async about(numbers: number[]): Promise<Record<string, Said>> {
    const news = numbers.filter((number) => !(number in this.kept));
    for (let i = 0; i < news.length; i += AT_ONCE) {
      const some = news.slice(i, i + AT_ONCE);
      const question = {
        ids: some.map((appid) => ({ appid })),
        context: { language: "english", country_code: "US" },
        data_request: { include_assets: true, include_basic_info: true, include_categories: true, include_release: true },
      };
      try {
        const url = `https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json=${encodeURIComponent(JSON.stringify(question))}`;
        const answer = await this.ask(url, { signal: AbortSignal.timeout(15_000) });
        if (!answer.ok) break;
        const items = ((await answer.json()) as { response?: { store_items?: Item[] } }).response?.store_items ?? [];
        for (const number of some) this.kept[number] = read(items.find((item) => item.appid === number) ?? {});
        fs.mkdirSync(path.dirname(this.file), { recursive: true });
        fs.writeFileSync(this.file, JSON.stringify(this.kept));
      } catch {
        break;   // no internet: the games are listed without it, and the next look at them asks again
      }
    }
    return this.kept;
  }
}
