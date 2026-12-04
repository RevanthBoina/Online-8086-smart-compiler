import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';

const build = spawnSync('cargo', ['build', '--release', '--target', 'wasm32-unknown-unknown', '-p', 'assembly-engine'], { stdio: 'inherit' });
if (build.error) {
  console.error('Could not start cargo. Install Rust and the wasm32-unknown-unknown target first.');
  process.exit(1);
}
if (build.status !== 0) process.exit(build.status ?? 1);
mkdirSync('web/public', { recursive: true });
mkdirSync('web/src/generated', { recursive: true });
copyFileSync('target/wasm32-unknown-unknown/release/assembly_engine.wasm', 'web/public/engine.wasm');
// Keep the legacy public URL, but bundle the same bytes as a hashed Vite asset
// so an updated frontend never receives an older cached engine.
copyFileSync('target/wasm32-unknown-unknown/release/assembly_engine.wasm', 'web/src/generated/engine.wasm');
console.log('Built the public and versioned-bundle engine assets');
