import { spawnSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';

const build = spawnSync(
  'cargo',
  ['build', '--release', '--target', 'wasm32-unknown-unknown', '-p', 'assembly-engine'],
  { stdio: 'inherit' },
);
if (build.error) {
  console.error('Could not start cargo. Install Rust and the wasm32-unknown-unknown target first.');
  process.exit(1);
}
if (build.status !== 0) process.exit(build.status ?? 1);

// One copy, in one place. `web/src/generated` is Vite's public directory *and*
// the source of the imported, fingerprinted asset, so the module is fetched
// through a hashed URL while the legacy unversioned URL keeps working.
mkdirSync('web/src/generated', { recursive: true });
copyFileSync(
  'target/wasm32-unknown-unknown/release/assembly_engine.wasm',
  'web/src/generated/engine.wasm',
);
console.log('Built web/src/generated/engine.wasm');
