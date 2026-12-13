import '@testing-library/jest-dom/vitest';
import { readFileSync } from 'node:fs';

/**
 * Real-engine test harness.
 *
 * The unit tests load the actual `engine.wasm` artifact, so assertions about
 * registers, flags, memory and faults are checking the Rust implementation
 * rather than a mock. If the module has not been built yet the helper throws a
 * message that names the missing command.
 */
let cached: ArrayBuffer | null = null;
let cachedEngine: WebAssembly.Instance | null = null;

// Resolved from the project root: Vitest runs with the repo as its cwd.
const WASM_PATH = 'web/src/generated/engine.wasm';

export function wasmBytes(): ArrayBuffer {
  if (cached) return cached.slice(0);
  let buffer: Uint8Array;
  try {
    buffer = readFileSync(WASM_PATH);
  } catch {
    throw new Error(
      'web/src/generated/engine.wasm is missing. Run `npm run build:wasm` before `npm test`.',
    );
  }
  const copy = buffer.buffer.slice(
    buffer.byteOffset,
    buffer.byteOffset + buffer.byteLength,
  ) as ArrayBuffer;
  cached = copy;
  return copy.slice(0);
}

export async function wasmInstance(): Promise<WebAssembly.Instance> {
  if (cachedEngine) return cachedEngine;
  const { instance } = await WebAssembly.instantiate(wasmBytes(), {});
  cachedEngine = instance;
  return instance;
}

/** Route `fetch` for engine.wasm to the real artifact on disk. */
export function stubWasmFetch() {
  return async (input: RequestInfo | URL): Promise<Response> => {
    const url = typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
    if (!/engine(?:-[\w-]+)?\.wasm(?:\?.*)?$/.test(url))
      return new Response('not found', { status: 404 });
    return new Response(wasmBytes(), {
      status: 200,
      headers: { 'content-type': 'application/wasm' },
    });
  };
}
