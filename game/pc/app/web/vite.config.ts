import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';
import { api } from './mock/api.mjs';

export default defineConfig({
  plugins: [
    svelte(),
    // In development the fixtures answer as the program would.
    { name: 'fixtures', configureServer: (server) => void server.middlewares.use(api()) },
  ],
  // The program's CSP allows 'self' only: nothing may be inlined as data: or as a script.
  build: { assetsInlineLimit: 0, modulePreload: { polyfill: false } },
});
