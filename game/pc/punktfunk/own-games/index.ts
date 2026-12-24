// Punktfunk plugin "own-games": lists the games of one folder on the PC. ../../setup.ps1 puts it together with what it uses and installs it.
import { pluginStateDir } from "@punktfunk/host";
import { defineLibraryPlugin, isDir } from "@punktfunk/plugin-kit/library";
import { Duration, Effect, Schema } from "effect";
import { entry } from "./entry.ts";
import { Answers } from "./games/about.ts";
import { games, opened } from "./games/folder.ts";
import { FRAMES } from "./games/known.ts";
import { smooth } from "./games/smooth.ts";

const Config = Schema.Struct({
  folder: Schema.String.annotate({
    title: "Games folder",
    description: "One folder a game, in folders named after consoles: Switch 2, Nintendo 64, PC, My games.",
  }).pipe(Schema.withDecodingDefaultKey(Effect.succeed("C:\\Games"), { encodingStrategy: "omit" })),
  only: Schema.Array(Schema.String).annotate({
    title: "Only these",
    description: "Folders in it to list, such as Switch 2\\My game. Empty lists every game.",
  }).pipe(Schema.withDecodingDefaultKey(Effect.succeed([]), { encodingStrategy: "omit" })),
  smooth: Schema.String.annotate({ title: "Lossless Scaling", description: "Where its program is. Every game can then be as smooth as the TV." }).pipe(
    Schema.withDecodingDefaultKey(Effect.succeed(""), { encodingStrategy: "omit" }),
  ),
});

const plugin = defineLibraryPlugin({
  name: "own-games",
  title: "Games folder",
  configSchema: Config,
  detect: (cfg) => Effect.sync(() => opened(cfg.folder, cfg.only).some(isDir)),
  scan: (cfg) =>
    Effect.gen(function* () {
      const { games: found, without } = games(cfg.folder, cfg.only);
      for (const dir of without) yield* Effect.logInfo(`no program found in ${dir}`);
      const answers = new Answers(pluginStateDir("own-games"));
      return yield* Effect.promise(async () => {
        const list = [];
        for (const { game, lookUp, way } of found) list.push({ ...game, ...(lookUp && (await answers.about(lookUp.name, lookUp.since))), ...(way && { title: game.title }) });
        return smooth(list, cfg.smooth).map(entry);
      });
    }),
  wants: (cfg) => opened(cfg.folder, cfg.only),
  // Some ways to play are there only with what lies in FRAMES.
  watchDirs: (cfg) => [...opened(cfg.folder, cfg.only), FRAMES],
  // A game that saves into its own folder would otherwise have the folder read again every 30 s while it is played.
  minInterval: Duration.minutes(1),
});

export default plugin.def;
