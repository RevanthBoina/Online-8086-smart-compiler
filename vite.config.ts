import { defineConfig } from 'vitest/config';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';
import { fileURLToPath } from 'node:url';

/**
 * GitHub Pages serves this project from a repository sub-path. Set
 * `VITE_BASE` to override (for example `/` when serving from a domain root);
 * the default matches the real repository slug.
 */
const base = process.env.VITE_BASE ?? '/Online-8086-smart-compiler/';

const page = (name: string) => fileURLToPath(new URL(name, import.meta.url));

/**
 * Dev-server only: serve the compiler at `/compile` and `/compile/` like the
 * production bundle does (where `compile/index.html` is a real file). Without
 * this, `npm run dev` would only expose `/compile.html`.
 */
const compileRoute = {
  name: '8086-compile-route',
  configureServer(server: {
    middlewares: {
      use: (handler: (req: { url?: string }, res: unknown, next: () => void) => void) => void;
    };
  }) {
    server.middlewares.use((req, _res, next) => {
      if (req.url === '/compile' || req.url === '/compile/' || req.url?.startsWith('/compile/?')) {
        req.url = '/compile.html';
      }
      next();
    });
  },
};

export default defineConfig({
  plugins: [react(), tailwindcss(), compileRoute],
  base,
  // There is no verbatim public directory: the single WASM artifact lives in
  // `web/src/generated` (written by `scripts/build-wasm.mjs`) and is imported
  // as a hashed asset. `scripts/postbuild.mjs` also copies those same bytes to
  // `dist/engine.wasm` for the legacy unversioned URL. Files inside a Vite
  // `publicDir` are excluded from the asset pipeline, so it cannot be one.
  publicDir: false,
  server: { host: '0.0.0.0', allowedHosts: true },
  preview: { host: '0.0.0.0' },
  build: {
    outDir: 'dist',
    rollupOptions: {
      // Three real HTML entry points so every route is a static file:
      //   /compile/        -> compile/index.html   (the compiler itself)
      //   /                -> index.html           (redirects to /compile/)
      //   /dev.html        -> dev.html             (local renderer harness)
      input: {
        // Named "main" so Vite injects the tag as `<base>/assets/main-*.js`.
        main: page('compile.html'),
        index: page('index.html'),
        dev: page('dev.html'),
      },
      output: {
        // Monaco is by far the largest dependency and changes only when it is
        // upgraded, so it gets its own long-lived chunk instead of being
        // re-downloaded with every application change.
        manualChunks: (id: string) =>
          id.includes('node_modules/monaco-editor') || id.includes('@monaco-editor')
            ? 'monaco'
            : id.includes('node_modules')
              ? 'vendor'
              : undefined,
      },
    },
  },
  test: {
    environment: 'jsdom',
    setupFiles: ['./web/tests/setup.ts'],
    include: ['web/**/*.test.{ts,tsx}'],
    // Vite's build-time asset inlining is irrelevant for unit tests.
    assetsInclude: ['**/*.wasm'],
  },
});
