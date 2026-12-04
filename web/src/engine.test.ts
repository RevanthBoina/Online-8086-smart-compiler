import { afterEach, describe, expect, it, vi } from 'vitest';
import { loadEngine } from './engine';

afterEach(() => vi.restoreAllMocks());
describe('WASM loader', () => {
  it('reports a missing module', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: false, status: 404 }));
    await expect(loadEngine()).rejects.toThrow('HTTP 404');
    vi.unstubAllGlobals();
  });
  it('checks the ABI of the instantiated module', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue({ ok: true, arrayBuffer: async () => new ArrayBuffer(0) }));
    vi.spyOn(WebAssembly, 'instantiate').mockResolvedValue({ instance: { exports: { engine_abi_version: () => 1 } } } as never);
    await expect(loadEngine()).resolves.toEqual({ abiVersion: 1 });
    vi.unstubAllGlobals();
  });
});
