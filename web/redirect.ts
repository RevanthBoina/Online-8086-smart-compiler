/**
 * The site root is only a signpost: the compiler lives at `compile/`.
 *
 * The URL helpers come from `src/routing` so the root redirect, the 404 page
 * and the harness agree on the base path. The HTML also carries a meta refresh
 * and a link, so a visitor never depends on this module loading at all.
 */
import { compileUrl, isAssetPath, isCompilePath } from './src/routing';

const { pathname, baseURI } = window.location;

function goToCompiler(): void {
  if (isCompilePath(pathname) || isAssetPath(pathname)) return;
  const target = compileUrl(baseURI);
  // `replace` keeps the back button useful; the meta refresh in the HTML is a
  // JavaScript-free fallback that GitHub Pages serves as-is.
  window.location.replace(target);
}

goToCompiler();
// Run again on a bfcache restore, where the script does not re-execute.
window.addEventListener('pageshow', (event) => {
  if (event.persisted) goToCompiler();
});

export {};
