import { expect, test } from '@playwright/test';

/**
 * Verification against the deployed GitHub Pages site.
 *
 * This spec only runs when `LIVE_BASE_URL` points at a live deployment (the
 * `verify-live` job in `.github/workflows/deploy.yml` does that after a deploy).
 * It opens the real URL, drives the real buttons and reads the real register
 * panel, so "the URL works" means the Rust WASM engine actually executed.
 */
const live = process.env.LIVE_BASE_URL;

test.skip(!live, 'Set LIVE_BASE_URL to verify a deployed site.');

test.describe('deployed compiler', () => {
  test('serves /compile/ with a working Rust WebAssembly engine', async ({ page }) => {
    const failedAssets: string[] = [];
    const consoleErrors: string[] = [];
    let fingerprintedEngine = false;
    page.on('request', (request) => {
      if (/\/assets\/engine-[\w-]+\.wasm(?:\?|$)/.test(request.url())) fingerprintedEngine = true;
    });
    page.on('requestfailed', (request) => {
      if (/\.(?:js|css|wasm|woff2?)(\?|$)/.test(request.url())) failedAssets.push(request.url());
    });
    page.on('response', (response) => {
      if (response.status() >= 400 && /\.(?:js|css|wasm)$/.test(response.url())) {
        failedAssets.push(`${response.status()} ${response.url()}`);
      }
    });
    page.on('console', (message) => {
      if (message.type() === 'error') consoleErrors.push(message.text());
    });

    await page.goto(`${live}/compile/`, { waitUntil: 'networkidle' });

    await expect(page.getByRole('heading', { name: /8086 Smart Compiler/ })).toBeVisible();
    // The header renders the live engine state: a green "Ready" plus the "WASM"
    // detail when the Rust module has been instantiated.
    const status = page.getByRole('status', { name: 'Engine connection' });
    await expect(status).toContainText('Ready');
    await expect(status).toContainText('WASM');
    await expect(page.locator('.monaco-editor')).toBeVisible();

    expect(fingerprintedEngine).toBe(true);
    expect(failedAssets, failedAssets.join('\n')).toEqual([]);
    expect(consoleErrors, consoleErrors.join('\n')).toEqual([]);

    // Assemble, run and read the machine state produced by the Rust engine.
    await page.getByTestId('control-assemble').click();
    await expect(page.getByTestId('control-step')).toBeEnabled();

    await page.getByTestId('control-run').click();
    await expect(page.getByTestId('reg-AX')).toContainText('000F');
    await expect(page.getByTestId('reg-BX')).toContainText('000A');
    await expect(page.getByTestId('reg-CX')).toContainText('000F');
    await expect(page.getByTestId('reg-IP')).toContainText('000B');
    await page.getByRole('button', { name: 'Flags', exact: true }).click();
    await expect(page.getByTestId('flag-PF')).toContainText('1');
    await expect(page.getByTestId('control-step')).toBeDisabled();

    // A refresh must keep working: /compile/ is a real file, not an SPA route.
    await page.reload({ waitUntil: 'networkidle' });
    await expect(page.getByRole('status', { name: 'Engine connection' })).toContainText('Ready');
    await page.getByTestId('control-assemble').click();
    await page.getByTestId('control-step').click();
    await expect(page.getByTestId('reg-AX')).toContainText('0005');
  });

  test('serves the root redirect and the engine module', async ({ page, request }) => {
    // The root is a signpost. It redirects on its own (meta refresh plus the
    // module script), and if a browser blocks both there is still a link. What
    // matters is the outcome: a visitor who opens the project root ends up in
    // a working compiler, not on a dead end.
    await page.goto(`${live}/`);
    const landed = await page
      .waitForURL(/\/compile\/?$/, { timeout: 20000 })
      .then(() => true)
      .catch(() => false);
    if (!landed) {
      // Only a browser that blocked both redirect paths still shows the link.
      const link = page.getByRole('link', { name: /continue to \/compile\// });
      await expect(link).toBeVisible();
      await link.click();
      await page.waitForURL(/\/compile\/?$/, { timeout: 20000 });
    }
    await expect(page.getByRole('status', { name: 'Engine connection' })).toContainText('Ready');
    await expect(page.getByTestId('control-assemble')).toBeVisible();

    const wasm = await request.get(`${live}/engine.wasm`);
    expect(wasm.status()).toBe(200);
    const magic = (await wasm.body()).subarray(0, 4);
    expect([...magic]).toEqual([0x00, 0x61, 0x73, 0x6d]);
  });

  test('serves the engine harness and executes there too', async ({ page }) => {
    await page.goto(`${live}/dev.html`);
    // The harness auto-runs on load, so the JSON is there without a click.
    const output = page.locator('#output');
    await expect(output).toContainText('"status": "halted"');
    await expect(output).toContainText('"ax": 15');
  });
});
