import { expect, test } from '@playwright/test';
import { readFile } from 'node:fs/promises';

/**
 * Browser integration tests.
 *
 * These run in GitHub Actions against the production bundle, so they exercise
 * the GitHub Pages base path, the `/compile` entry point and the real
 * `engine.wasm` fetch. The development sandbox cannot download a browser, so
 * locally the same behaviour is covered by the Vitest suites, which load the
 * identical WASM bytes.
 */

test.describe('compiler workspace', () => {
  test('loads the real Rust WebAssembly engine at /compile', async ({ page }) => {
    const consoleErrors: string[] = [];
    const failedRequests: string[] = [];
    page.on('console', message => {
      if (message.type() === 'error') consoleErrors.push(message.text());
    });
    page.on('requestfailed', request => {
      const url = request.url();
      if (/\.(?:js|css|wasm|woff2?)(\?|$)/.test(url)) failedRequests.push(url);
    });

    await page.goto('./compile/');
    await expect(page.getByRole('heading', { name: /8086 Smart Compiler/ })).toBeVisible();
    await expect(page.getByRole('status', { name: 'Engine connection' })).toContainText('Ready');
    await expect(page.getByRole('status', { name: 'Engine connection' })).toContainText('Ready');
    await expect(page.locator('.monaco-editor')).toBeVisible();

    expect(consoleErrors, consoleErrors.join('\n')).toEqual([]);
    expect(failedRequests, failedRequests.join('\n')).toEqual([]);
  });

  test('ignores a stale unversioned WASM asset', async ({ page }) => {
    let legacyRequested = false;
    let fingerprintedRequested = false;
    await page.route('**/engine.wasm', async route => {
      legacyRequested = true;
      await route.fulfill({ status: 200, contentType: 'application/wasm', body: 'stale engine' });
    });
    page.on('request', request => {
      if (/\/assets\/engine-[\w-]+\.wasm(?:\?|$)/.test(request.url())) fingerprintedRequested = true;
    });
    await page.goto('./compile/');
    await expect(page.getByRole('status', { name: 'Engine connection' })).toContainText('Ready');
    expect(fingerprintedRequested).toBe(true);
    expect(legacyRequested).toBe(false);
  });

  test('assembles, runs and reaches the canonical final state', async ({ page }) => {
    await page.goto('./compile/');
    await expect(page.getByRole('status', { name: 'Engine connection' })).toContainText('Ready');

    await page.getByTestId('control-assemble').click();
    await expect(page.getByTestId('control-step')).toBeEnabled();

    await page.getByTestId('control-run').click();
    await expect(page.getByTestId('reg-AX')).toContainText('000F');
    await expect(page.getByTestId('reg-BX')).toContainText('000A');
    await expect(page.getByTestId('reg-CX')).toContainText('000F');

    // HLT is terminal.
    await expect(page.getByTestId('control-step')).toBeDisabled();
    await expect(page.getByTestId('control-reset')).toBeEnabled();

    await page.getByTestId('control-reset').click();
    await expect(page.getByTestId('reg-AX')).toContainText('0000');
  });

  test('steps one instruction and shows real flags', async ({ page }) => {
    await page.goto('./compile/');
    await page.getByTestId('control-assemble').click();
    await expect(page.getByTestId('control-step')).toBeEnabled();

    await page.getByTestId('control-step').click();
    await expect(page.getByTestId('reg-AX')).toContainText('0005');
    await expect(page.getByTestId('reg-AL')).toContainText('05');
  });

  test('shows diagnostics for invalid source', async ({ page }) => {
    // `?src=` loads exact source, so this does not depend on editor keystrokes.
    await page.goto(`./compile/?src=${encodeURIComponent('MOV AX, 1\nSHL AX, 2\n')}`);
    await expect(page.getByRole('status', { name: 'Engine connection' })).toContainText('Ready');
    await page.getByTestId('control-assemble').click();
    await page.getByRole('button', { name: /Errors · View diagnostics/ }).click();
    await expect(page.getByTestId('build-summary')).toContainText('Assembly failed');
    const diagnostics = page.getByTestId('diagnostics');
    await expect(diagnostics).toContainText('E3009');
    // The diagnostic points at the offending shift count on line 2.
    await expect(diagnostics).toContainText('line 2, column 9');
  });

  test('a runtime fault is reported with its source line', async ({ page }) => {
    await page.goto(`./compile/?src=${encodeURIComponent('MOV AX, 1\nDIV BL\n')}`);
    await page.getByTestId('control-assemble').click();
    await expect(page.getByTestId('control-step')).toBeEnabled();
    await page.getByTestId('control-step').click();
    await page.getByTestId('control-step').click();
    await page.getByRole('button', { name: /Errors · View diagnostics/ }).click();
    const fault = page.getByTestId('runtime-fault');
    await expect(fault).toContainText('division-error');
    await expect(fault).toContainText('division');
    await expect(page.getByTestId('control-step')).toBeDisabled();
  });

  test('downloads the actual encoded image and invalidates it on source edits', async ({ page }) => {
    const source = 'MOV AX, 1234h\nMOV BX, AX\nADD AX, BX\nHLT\nvalue: DB 0ABh, 0CDh\nwordval: DW 1234h';
    await page.goto(`./compile/?src=${encodeURIComponent(source)}`);
    await expect(page.getByRole('status', { name: 'Engine connection' })).toContainText('Ready');
    await page.getByRole('button', { name: 'Machine', exact: true }).click();
    await page.getByRole('button', { name: 'Refresh', exact: true }).click();
    await expect(page.getByLabel('Machine code inspector')).toContainText('B8 34 12 89 C3 01 D8 F4 AB CD 34 12');
    const downloadPromise = page.waitForEvent('download');
    await page.getByRole('button', { name: 'Download .bin' }).click();
    const download = await downloadPromise;
    expect(Array.from(await readFile(await download.path() as string))).toEqual([0xb8,0x34,0x12,0x89,0xc3,0x01,0xd8,0xf4,0xab,0xcd,0x34,0x12]);
    await page.locator('.monaco-editor textarea').first().focus();
    await page.keyboard.press('End');
    await page.keyboard.type(' ');
    await expect(page.getByRole('button', { name: 'Download .bin' })).toBeDisabled();
    await page.getByRole('button', { name: 'Refresh', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Download .bin' })).toBeEnabled();
  });

  test('refresh keeps /compile working', async ({ page }) => {
    await page.goto('./compile/');
    await expect(page.getByRole('status', { name: 'Engine connection' })).toContainText('Ready');
    await page.reload();
    await expect(page.getByRole('status', { name: 'Engine connection' })).toContainText('Ready');
  });
});

test.describe('engine harness', () => {
  test('reports the real engine result for the canonical program', async ({ page }) => {
    await page.goto('./dev.html');
    await expect(page.locator('#output')).toContainText('"ax": 15');
    await expect(page.locator('#output')).toContainText('"status": "halted"');
    // The host frees each result inside the call, so nothing stays allocated.
    await expect(page.locator('#output')).toContainText('"liveAllocations": 0');
  });
});

test('recovers a fault by editing at the retained checkpoint', async ({ page }) => {
  const source = 'MOV AX, 8\nMOV CX, 2\nDIV BL\nHLT';
  await page.goto(`./compile/?src=${encodeURIComponent(source)}`);
  await expect(page.getByRole('status', { name: 'Engine connection' })).toContainText('Ready');
  await page.getByTestId('control-assemble').click();
  await page.getByTestId('control-step').click();
  await page.getByTestId('control-step').click();
  await page.getByTestId('control-step').click();
  await expect(page.getByText(/faulted/)).toBeVisible();
  await expect(page.getByTestId('reg-AX')).toContainText('0008');
  await page.locator('.monaco-editor').click();
  await page.keyboard.press('Control+A');
  await page.keyboard.insertText(source.replace('DIV BL', 'DIV CL'));
  await expect(page.getByText(/Unapplied changes/)).toBeVisible();
  await expect(page.getByTestId('reg-AX')).toContainText('0008');
  await page.getByTestId('control-apply').click();
  await expect(page.getByTestId('reg-AX')).toContainText('0004');
  await expect(page.getByText(/halted/)).toBeVisible();
  await page.getByTestId('control-back').click();
  await expect(page.getByText(/paused/)).toBeVisible();
});

test('rewinds real memory changes and changes speed while running', async ({ page }) => {
  const source = 'MOV AX, 1234h\nMOV WORD PTR [20h], AX\nagain: JMP again';
  await page.goto(`./compile/?src=${encodeURIComponent(source)}`);
  await expect(page.getByRole('status', { name: 'Engine connection' })).toContainText('Ready');
  await page.getByTestId('control-assemble').click();
  await page.getByTestId('control-step').click();
  await page.getByTestId('control-step').click();
  await page.getByRole('button', { name: 'Memory', exact: true }).click();
  await expect(page.getByTestId('mem-00020')).toContainText('34');
  await page.getByTestId('control-back').click();
  await expect(page.getByTestId('mem-00020')).toContainText('00');
  await page.getByTestId('control-run').click();
  await page.getByLabel('Execution speed').focus();
  await page.getByLabel('Execution speed').press('End');
  await expect(page.getByLabel('Execution speed')).toHaveAttribute('aria-valuetext', '1000 instructions per second');
  await expect(page.getByTestId('mem-00020')).toContainText('34');
  await page.getByTestId('control-run').click();
  await expect(page.getByTestId('control-run')).toContainText('Continue');
});

test('opens the inspector beside the editor and provides an on-demand manual', async ({ page }) => {
  await page.goto('./compile/');
  await expect(page.getByRole('status', { name: 'Engine connection' })).toContainText('Ready');
  await expect(page.getByRole('complementary', { name: 'Inspector', exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'CPU', exact: true })).toHaveAttribute('aria-pressed', 'true');
  for (const control of ['assemble', 'run', 'step', 'back', 'reset']) {
    await expect(page.locator('.editor-heading').getByTestId(`control-${control}`)).toBeVisible();
  }
  await expect(page.getByText('main.asm')).toHaveCount(0);
  await expect(page.getByText('Rust engine', { exact: false })).toHaveCount(0);
  await page.getByRole('button', { name: 'Instruction manual' }).click();
  const manual = page.getByRole('dialog', { name: 'Instruction manual' });
  await expect(manual).toContainText('Supported instructions');
  await expect(manual).toContainText('Registers and flags');
  await expect(manual).toContainText('Keys and inspection');
  await page.keyboard.press('Escape');
  await expect(manual).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Instruction manual' })).toBeFocused();
  await page.getByRole('button', { name: 'Close inspector' }).click();
  await expect(page.getByRole('complementary', { name: 'Inspector', exact: true })).toHaveCount(0);
  await page.getByRole('button', { name: 'Inspector', exact: true }).click();
  await expect(page.getByRole('complementary', { name: 'Inspector', exact: true })).toBeVisible();
});

test('keeps the editor usable when the default inspector is open on mobile', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('./compile/');
  await expect(page.getByRole('status', { name: 'Engine connection' })).toContainText('Ready');
  const editor = page.locator('.monaco-editor');
  const inspector = page.getByRole('complementary', { name: 'Inspector', exact: true });
  await expect(editor).toBeVisible();
  const editorBox = await editor.boundingBox();
  const inspectorBox = await inspector.boundingBox();
  expect(editorBox).not.toBeNull();
  expect(inspectorBox).not.toBeNull();
  expect(inspectorBox!.y).toBeGreaterThan(editorBox!.y + editorBox!.height - 1);
  await page.getByRole('button', { name: 'Instruction manual' }).click();
  await expect(page.getByRole('dialog', { name: 'Instruction manual' })).toBeVisible();
  await page.getByRole('button', { name: 'Close instruction manual' }).click();
});
