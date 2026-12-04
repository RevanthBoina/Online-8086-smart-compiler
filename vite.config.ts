import { defineConfig } from 'vitest/config';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';

export default defineConfig({
  plugins: [react(), tailwindcss()],
  publicDir: 'web/public',
  server: { host: '0.0.0.0', allowedHosts: true },
  test: { environment: 'jsdom', setupFiles: ['./web/tests/setup.ts'], include: ['web/**/*.test.{ts,tsx}'] },
});
