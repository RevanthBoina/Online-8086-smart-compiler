import { defineConfig, devices } from '@playwright/test';

/**
 * End-to-end checks.
 *
 * The suite runs against the *production* bundle served by `vite preview`, so
 * the GitHub Pages base path, the `/compile` entry point and the WASM fetch all
 * behave exactly as they will once deployed. Set `E2E_TARGET=built` (the
 * default in CI) to build first; `E2E_TARGET=dev` runs against `vite dev`.
 */
const PORT = Number(process.env.E2E_PORT ?? 4173);
const baseURL = `http://127.0.0.1:${PORT}`;
const dev = process.env.E2E_TARGET === 'dev';

export default defineConfig({
  testDir: './web/tests',
  testMatch: '*.spec.ts',
  // `live.spec.ts` targets a deployed site; the other specs use the webServer.
  testIgnore: process.env.LIVE_BASE_URL ? undefined : '**/live.spec.ts',
  timeout: 60_000,
  expect: { timeout: 15_000 },
  fullyParallel: false,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI
    ? [['list'], ['json', { outputFile: 'playwright-report/results.json' }]]
    : 'list',
  use: {
    baseURL: process.env.LIVE_BASE_URL
      ? process.env.LIVE_BASE_URL
      : dev
        ? `${baseURL}/`
        : `${baseURL}/Online-8086-smart-compiler/`,
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'] } }],
  // CI builds and serves the bundle itself (`E2E_EXTERNAL_SERVER=1`) so a slow
  // build cannot be mistaken for a test failure. Locally Playwright manages it.
  webServer:
    process.env.E2E_EXTERNAL_SERVER === '1'
      ? undefined
      : {
          command: dev
            ? `npx vite --host 127.0.0.1 --port ${PORT} --strictPort`
            : `npm run build && npx vite preview --host 127.0.0.1 --port ${PORT} --strictPort`,
          url: baseURL,
          reuseExistingServer: !process.env.CI,
          timeout: 240_000,
        },
});
