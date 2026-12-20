import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [sveltekit()],
  clearScreen: false,
  // Scan all views up front so opening a less common panel doesn't restart
  // the Vite client and discard the active telemetry buffer.
  optimizeDeps: {
    entries: ['src/routes/**/*.svelte', 'src/lib/**/*.svelte', 'src/lib/**/*.ts'],
    exclude: ['@lucide/svelte'],
    include: ['chart.js', 'three']
  },
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ['**/src-tauri/**']
    }
  },
  envPrefix: ['VITE_', 'TAURI_'],
  build: {
    target: 'esnext',
    minify: !process.env.TAURI_DEBUG ? 'esbuild' : false,
    sourcemap: !!process.env.TAURI_DEBUG
  }
});

