import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

const backend = 'http://127.0.0.1:9180';

export default defineConfig({
  root: import.meta.dirname,
  plugins: [react()],
  build: {
    // The content security policy allows files only, not data: addresses.
    assetsInlineLimit: 0,
  },
  server: {
    proxy: { '/api': backend },
  },
  test: {
    include: ['../tests/frontend/**/*.test.tsx'],
    environment: 'jsdom',
    setupFiles: ['../tests/frontend/setup.ts'],
  },
});
