import { describe, expect, it } from 'vitest';
import { appBase, compileUrl, isAssetPath, isCompilePath } from './routing';

describe('GitHub Pages routing', () => {
  it('builds for the real repository slug by default', () => {
    expect(appBase()).toBe('/Online-8086-smart-compiler/');
  });

  it('resolves /compile under the project sub-path', () => {
    expect(compileUrl('https://revanthboina.github.io/Online-8086-smart-compiler/')).toBe(
      'https://revanthboina.github.io/Online-8086-smart-compiler/compile/',
    );
    expect(compileUrl('http://127.0.0.1:4173/Online-8086-smart-compiler/')).toBe(
      'http://127.0.0.1:4173/Online-8086-smart-compiler/compile/',
    );
  });

  it('recognises the compiler path in both spellings', () => {
    expect(isCompilePath('/Online-8086-smart-compiler/compile/')).toBe(true);
    expect(isCompilePath('/Online-8086-smart-compiler/compile')).toBe(true);
    expect(isCompilePath('/Online-8086-smart-compiler/')).toBe(false);
  });

  it('does not redirect asset requests', () => {
    expect(isAssetPath('/Online-8086-smart-compiler/assets/main-abc.js')).toBe(true);
    expect(isAssetPath('/Online-8086-smart-compiler/engine.wasm')).toBe(true);
    expect(isAssetPath('/Online-8086-smart-compiler/dev.html')).toBe(true);
    expect(isAssetPath('/Online-8086-smart-compiler/compile/')).toBe(false);
  });
});
