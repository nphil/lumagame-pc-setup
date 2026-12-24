// What Wikipedia says of a game, for the games whose folder says nothing about them. It asks for no key.
import fs from "node:fs";
import path from "node:path";
import { squash } from "./folder.ts";

const WIKI = "https://en.wikipedia.org";
const ASK_AGAIN = 7 * 24 * 3600 * 1000;
/** What a folder's name may add to the game's: they are left out when nothing is called by the whole name. */
const EDITION = /\b(recompiled|recomp|decompiled|remake|remastered|remaster|redux|native|pc|port|hd|4k)\b/gi;

export interface About {
  /** The game's name as it is written, with the colon a folder cannot have. Only when the folder's is the same name. */
  title?: string;
  description: string;
  release_year?: number;
}
type Ask = (url: string, init: RequestInit) => Promise<Response>;
interface Page {
  key: string;
  title: string;
  description?: string;
}
const yearOf = (page: Page) => Number(/\b(19|20)\d\d\b/.exec(page.description ?? "")?.[0] ?? 0);

/** The game called `name`, of the games from `since` on when several are. `null` when there is no such game there; `undefined` when it
 *  could not be asked. */
export async function look(name: string, since = 0, ask: Ask = fetch): Promise<About | null | undefined> {
  const get = async (at: string) => {
    const answer = await ask(WIKI + at, {
      headers: { "user-agent": "LumaGame own-games (https://github.com/nphil/lumagame-pc-setup)" },
      signal: AbortSignal.timeout(8000),
    });
    if (!answer.ok) throw new Error(`HTTP ${answer.status}`);
    return answer.json();
  };
  try {
    for (const words of new Set([name, name.replace(EDITION, " ").replace(/\s+/g, " ").trim()])) {
      const { pages } = (await get(`/w/rest.php/v1/search/page?limit=10&q=${encodeURIComponent(words)}`)) as { pages: Page[] };
      const named = pages.filter(
        (p) => /\bvideo game\b/i.test(p.description ?? "") && squash(p.title.replace(/ \([^)]*\)$/, "")) === squash(words),
      );
      const page = named.find((p) => yearOf(p) >= since) ?? named[0];
      if (!page) continue;
      const { extract } = (await get(`/api/rest_v1/page/summary/${encodeURIComponent(page.key)}`)) as { extract: string };
      const year = yearOf(page);
      return {
        ...(words === name && { title: page.title.replace(/ \([^)]*\)$/, "") }),
        description: `${extract}\n\nFrom Wikipedia.`,
        ...(year && { release_year: year }),
      };
    }
    return null;
  } catch {
    return undefined;
  }
}

/** Answers kept in `dir`: a game that was found is not asked for again, one that was not after a week. */
export class Answers {
  private kept: Record<string, { at: number; about: About | null }> = {};
  constructor(
    private readonly dir: string,
    private readonly ask: Ask = fetch,
  ) {
    try {
      this.kept = JSON.parse(fs.readFileSync(this.file, "utf8"));
    } catch {}
  }
  private get file() {
    return path.join(this.dir, "about.json");
  }
  async about(name: string, since: number): Promise<About | null> {
    const key = `${squash(name)}-${since}`;
    const kept = this.kept[key];
    if (kept && (kept.about || Date.now() - kept.at < ASK_AGAIN)) return kept.about;
    const about = await look(name, since, this.ask);
    if (about === undefined) return kept?.about ?? null;
    this.kept[key] = { at: Date.now(), about };
    fs.mkdirSync(this.dir, { recursive: true });
    fs.writeFileSync(this.file, JSON.stringify(this.kept));
    return about;
  }
}
