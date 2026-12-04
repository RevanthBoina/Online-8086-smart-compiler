import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';

const build = spawnSync('cargo', ['build', '--release', '--target', 'wasm32-unknown-unknown', '-p', 'assembly-engine'], { stdio: 'inherit' });
if (build.error) {
  console.error('Could not start cargo. Install Rust and the wasm32-unknown-unknown target first.');
  process.exit(1);
}
if (build.status !== 0) process.exit(build.status ?? 1);
mkdirSync('web/public', { recursive: true });
copyFileSync('target/wasm32-unknown-unknown/release/assembly_engine.wasm', 'web/public/engine.wasm');
console.log('Built web/public/engine.wasm');
