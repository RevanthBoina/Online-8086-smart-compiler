/**
 * The site root is only a signpost: the compiler lives at `compile/`.
 *
 * The redirect target is inlined as a literal so this file has no imports: it
 * runs on the deployed site even if a module dependency fails to load, and the
 * root page can never trap a visitor on a dead end.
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
window.addEventListener('pageshow', event => {
  if (event.persisted) goToCompiler();
});

export {};
