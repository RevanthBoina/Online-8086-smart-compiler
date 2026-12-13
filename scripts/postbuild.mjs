/**
 * Post-build step: make the GitHub Pages output static-host safe.
 *
 * 1. `dist/compile.html` becomes `dist/compile/index.html`, so `/compile`,
 *    `/compile/` and a refresh all resolve to a real file on disk instead of
 *    relying on an SPA fallback (which GitHub Pages does not provide).
 * 2. `dist/compile/index.html` and `dist/index.html` are emitted as *directory*
 *    builds by Vite, so their asset URLs are already absolute under the base
 *    path. This script only verifies that:
 *      - every referenced asset exists,
 *      - `engine.wasm` was copied,
 *      - no `file://` or localhost URLs leaked into the output.
 * 3. `dist/404.html` mirrors the compiler, so unknown deep links still land on
 *    a working page instead of a GitHub 404.
 */
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  renameSync,
  statSync,
  writeFileSync,
} from 'node:fs';
import { join, relative } from 'node:path';

const dist = 'dist';
const failures = [];

function fail(message) {
  failures.push(message);
}

if (!existsSync(dist)) {
  console.error('postbuild: dist/ is missing — run this after vite build.');
  process.exit(1);
}

// 1. Move compile.html into compile/index.html ------------------------------
const compileHtml = join(dist, 'compile.html');
if (!existsSync(compileHtml)) {
  fail('dist/compile.html was not produced by the build.');
} else {
  mkdirSync(join(dist, 'compile'), { recursive: true });
  renameSync(compileHtml, join(dist, 'compile', 'index.html'));
}

// 2. GitHub Pages 404 fallback ----------------------------------------------
const compileIndex = join(dist, 'compile', 'index.html');
if (existsSync(compileIndex)) {
  const html = readFileSync(compileIndex, 'utf8');
  writeFileSync(join(dist, '404.html'), html);
  // `compile.html` is also kept as a redirect so old links keep working.
  writeFileSync(
    join(dist, 'compile.html'),
    html.replace(
      '</head>',
      '    <meta http-equiv="refresh" content="0; url=./compile/" />\n  </head>',
    ),
  );
}

// 3. Verify assets ----------------------------------------------------------
const base = process.env.VITE_BASE ?? '/Online-8086-smart-compiler/';
const normalizedBase = base.endsWith('/') ? base : `${base}/`;

function walk(directory) {
  const entries = [];
  for (const name of readdirSync(directory)) {
    const full = join(directory, name);
    if (statSync(full).isDirectory()) entries.push(...walk(full));
    else entries.push(full);
  }
  return entries;
}

const htmlFiles = walk(dist).filter((file) => file.endsWith('.html'));
for (const file of htmlFiles) {
  const html = readFileSync(file, 'utf8');
  const references = [...html.matchAll(/(?:src|href)="([^"]+)"/g)].map((match) => match[1]);
  for (const reference of references) {
    if (!reference.includes('.') && !reference.startsWith(normalizedBase)) continue; // plain routes like ./compile/
    if (reference.startsWith('data:') || reference.startsWith('http') || reference.startsWith('#'))
      continue;
    if (reference.startsWith('/') && !reference.startsWith(normalizedBase)) {
      fail(
        `${relative(dist, file)} references ${reference}, which is outside the base path ${normalizedBase}`,
      );
      continue;
    }
    const local = reference.startsWith(normalizedBase)
      ? join(dist, reference.slice(normalizedBase.length))
      : join(join(file, '..'), reference);
    if (!existsSync(local)) fail(`${relative(dist, file)} references missing asset ${reference}`);
  }
  if (html.includes('http://localhost') || html.includes('127.0.0.1')) {
    fail(`${relative(dist, file)} contains a localhost URL.`);
  }
}

// The browser loads a fingerprinted copy of the exact WASM built alongside this
// frontend. The unversioned `dist/engine.wasm` is a courtesy copy of the same
// bytes (old links and the deployment smoke test use it), taken from the one
// artifact on disk rather than a second build output.
const sourceWasm = 'web/src/generated/engine.wasm';
if (!existsSync(sourceWasm)) {
  fail('web/src/generated/engine.wasm is missing — run npm run build:wasm before npm run build.');
} else {
  copyFileSync(sourceWasm, join(dist, 'engine.wasm'));
}

const wasm = join(dist, 'engine.wasm');
const assetDir = join(dist, 'assets');
const bundledEngines = existsSync(assetDir)
  ? readdirSync(assetDir).filter((name) => /^engine-[\w-]+\.wasm$/.test(name))
  : [];
const matchingEngine = existsSync(wasm)
  ? bundledEngines.find((name) => readFileSync(join(assetDir, name)).equals(readFileSync(wasm)))
  : undefined;
if (existsSync(wasm) && !matchingEngine) {
  fail(
    'the fingerprinted WASM asset is missing or does not match dist/engine.wasm. Run npm run build:wasm before building.',
  );
}
// Vite may put the engine URL in a shared JS chunk rather than the HTML entry.
// Publish the verified fingerprint so deployment checks need not guess chunks.
if (matchingEngine) writeFileSync(join(dist, 'engine-asset.txt'), `assets/${matchingEngine}\n`);

if (!existsSync(join(dist, '.nojekyll'))) {
  writeFileSync(join(dist, '.nojekyll'), '');
}

if (failures.length) {
  console.error('postbuild: the production bundle is not GitHub Pages safe:');
  for (const failure of failures) console.error(`  - ${failure}`);
  process.exit(1);
}

console.log(`postbuild: dist/compile/index.html + dist/404.html ready (base ${normalizedBase}).`);
