import { rmSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'

const at = (path: string) => fileURLToPath(new URL(path, import.meta.url))

// shortcut: the built files are committed so the gallery works without a build; move the build to CI when one variation is chosen.
export default defineConfig({
  base: './',
  plugins: [
    react(),
    tailwindcss(),
    // The out folder holds the source, so it is never emptied. Only the old hashed files go.
    { name: 'clean-assets', apply: 'build', buildStart() { rmSync(at('../assets'), { recursive: true, force: true }) } },
  ],
  resolve: { alias: { '@': at('./src') } },
  build: { outDir: '..', emptyOutDir: false },
})
