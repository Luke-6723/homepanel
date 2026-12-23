import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

const backend = process.env.HOMEPANEL_BACKEND ?? 'http://127.0.0.1:9180';

export default defineConfig({
  root: import.meta.dirname,
  plugins: [react(), tailwindcss()],
  build: {
    // The content security policy allows files only, not data: addresses.
    assetsInlineLimit: 0,
  },
  server: {
    proxy: { '/api': { target: backend, ws: true } },
  },
  test: {
    include: ['../tests/frontend/**/*.test.tsx'],
    environment: 'jsdom',
    setupFiles: ['../tests/frontend/setup.ts'],
  },
});
