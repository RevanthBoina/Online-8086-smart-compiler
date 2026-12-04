/**
 * The site root is only a signpost: the compiler lives at `compile/`.
 *
 * This is a real module (not inline) because GitHub Pages' CSP-friendly setup
 * and Vite's HTML handling both prefer hashed module scripts.
 */
import { compileUrl, isAssetPath, isCompilePath } from './src/routing';

const { pathname, baseURI } = window.location;

if (!isCompilePath(pathname) && !isAssetPath(pathname)) {
  window.location.replace(compileUrl(baseURI));
}

export {};
