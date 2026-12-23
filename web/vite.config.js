import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

// `npm run dev` uses a running `hanabi serve`.
const target = 'http://localhost:7777'
export default defineConfig({
  plugins: [svelte()],
  server: { proxy: { '/api': target, '/ws': { target, ws: true, changeOrigin: true, rewriteWsOrigin: true } } },
})
