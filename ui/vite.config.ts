import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

// https://vite.dev/config/
export default defineConfig({
  plugins: [react()],
  // Prevent Vite from obscuring Rust errors
  clearScreen: false,
  server: {
    // Tauri expects a fixed port; fail if port is taken
    strictPort: true,
  },
  // env variables with TAURI_ prefix are accessible in frontend
  envPrefix: ['VITE_', 'TAURI_'],
})
