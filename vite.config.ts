import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import {defineConfig} from 'vite'

export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: {port: 1430, strictPort: true, watch: {ignored: ['**/target/**', '**/src-tauri/**']}},
  build: {target: 'safari16', chunkSizeWarningLimit: 1500},
})
