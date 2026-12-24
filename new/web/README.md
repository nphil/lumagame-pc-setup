# LumaGame PC page

The app's screen for the PC window, the phone and the tablet. Svelte 5 and Vite; `npm run build` makes `dist/`, plain files the service serves.

```
npm ci --include=dev
npm run dev                   # with the pretend service: ?mock=playing, update, asking, asleep, offline, refuse, stranger, ...
npm run check && npm test     # types; headline and event handling
npm run build
node check/layout.mjs         # every state, width, palette, 200 % text (SHARD=0/6 runs a part)
node check/behaviour.mjs      # button, refusals, tabs, panel, change line, fan
node check/smooth.mjs         # frame work, also on a 4x slower processor
node check/pictures.mjs out   # a picture of every state
```

The checks need Chromium (`CHROME=` picks it) and a fresh `dist/`; `ART=<folder>` gives the pretend games pictures.

- `fixtures/*.json`: the `/api/v1` answers, the contract with the service. `mock/`: the pretend service, with the real CSP.
- `src/lib`: calls, events, headline, look. `src/views`: start screen, four tabs, panel. `src/card`: the graphics card.
- `src/styles/tokens.css` is the only source of colour, radius and timing; `themes.css` holds the 42 palettes; `public/theme.js` applies the saved one before the first paint.
