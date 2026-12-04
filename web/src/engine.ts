export type Engine = { abiVersion: number };

/** Load the actual Rust-compiled module. Reject unavailable or incompatible builds. */
export async function loadEngine(): Promise<Engine> {
  const response = await fetch(`${import.meta.env.BASE_URL}engine.wasm`);
  if (!response.ok) throw new Error(`Could not fetch engine.wasm (HTTP ${response.status}). Run npm run build:wasm.`);
  const bytes = await response.arrayBuffer();
  const { instance } = await WebAssembly.instantiate(bytes, {});
  const version = instance.exports.engine_abi_version;
  if (typeof version !== 'function' || version() !== 1) throw new Error('Unsupported engine ABI. Rebuild the WASM module.');
  return { abiVersion: 1 };
}
