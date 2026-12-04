import { test, expect } from '@playwright/test';
test('loads the real Rust WebAssembly module', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Assembly Lab.' })).toBeVisible();
  await expect(page.getByRole('status')).toHaveText('WebAssembly engine ready · ABI v1');
  await expect(page.locator('.monaco-editor')).toBeVisible();
});
