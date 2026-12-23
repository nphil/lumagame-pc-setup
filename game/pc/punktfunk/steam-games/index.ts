// Punktfunk plugin "steam-games": lists the games Steam has on the PC. It stands in for Punktfunk's own Steam plugin, under the same ids: with
// that one Punktfunk has Steam open a game itself, over its shop and its offers, and Steam waits for an answer when the game has more than one
// way to start. ../../setup.ps1 puts it together with what it uses and installs it.
import { pluginStateDir } from "@punktfunk/host";
import { defineLibraryPlugin, isDir } from "@punktfunk/plugin-kit/library";
import { Effect, Schema } from "effect";
import { entry } from "./entry.ts";
import { accounts, collections, games, libraries } from "./games/steam.ts";
import { Shop } from "./games/store.ts";

const Config = Schema.Struct({
  steam: Schema.String.annotate({ title: "Steam", description: "The folder Steam is installed in." }).pipe(
    Schema.withDecodingDefaultKey(Effect.succeed("C:\\Program Files (x86)\\Steam"), { encodingStrategy: "omit" }),
  ),
});

const plugin = defineLibraryPlugin({
  name: "steam-games",
  store: "steam",
  title: "Steam",
  configSchema: Config,
  detect: (cfg) => Effect.sync(() => libraries(cfg.steam).some(isDir)),
  scan: (cfg) => Effect.promise(async () => (await games(cfg.steam, new Shop(pluginStateDir("steam-games")))).map(entry)),
  launchers: () => [
    { external_id: "big-picture", title: "Steam Big Picture", role: "launcher", icon: "steam", launch: { kind: "steam_ui", value: "bigpicture" }, platform: "PC" },
    { external_id: "desktop", title: "Steam", role: "launcher", icon: "steam", launch: { kind: "steam_ui", value: "desktop" }, platform: "PC" },
  ],
  // Only the files in them: a folder read with all that is below it would have Punktfunk open every file of every game.
  wants: (cfg) => libraries(cfg.steam).map((path) => ({ path, files: true })),
  watchDirs: (cfg) => [...libraries(cfg.steam), ...accounts(cfg.steam).flatMap((account) => [account, collections(account)])].filter(isDir),
});

export default plugin.def;
