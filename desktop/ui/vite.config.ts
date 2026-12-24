import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import tailwindcss from '@tailwindcss/vite'
// Embed the town SVG so rendering does not depend on the Windows SVG MIME mapping.
export default defineConfig({ base: './', plugins: [vue(), tailwindcss()], build: { target: 'chrome80', assetsInlineLimit: 8192 } })
