/**
 * Route helpers.
 *
 * GitHub Pages is a static host: it has no SPA fallback, so `/compile` must be
 * a real file. The build emits `compile/index.html` for that reason; these
 * helpers only decide the canonical URL.
 */

/** Directory the app is built for, e.g. `/Online-8086-smart-compiler/`. */
export function appBase(): string {
  const base = import.meta.env.BASE_URL || '/';
  return base.endsWith('/') ? base : `${base}/`;
}

/** Absolute URL of the compiler entry point. */
export function compileUrl(baseURI: string = appBase()): string {
  return new URL('compile/', baseURI).href;
}

/** True when the current path is already the compiler page. */
export function isCompilePath(pathname: string): boolean {
  return /\/compile\/?$/.test(pathname);
}

/** True when a path is an asset, i.e. not a page the redirect should handle. */
export function isAssetPath(pathname: string): boolean {
  return /\.[a-z0-9]+$/i.test(pathname);
}
