import { describe, expect, it } from 'vitest';
import { appBase, compileUrl, isAssetPath, isCompilePath } from './routing';

describe('GitHub Pages routing', () => {
  it('builds for the real repository slug by default', () => {
    expect(appBase()).toBe('/Online-8086-Smart-Compiler/');
  });

  it('resolves /compile under the project sub-path', () => {
    expect(compileUrl('https://revanthboina.github.io/Online-8086-Smart-Compiler/')).toBe(
      'https://revanthboina.github.io/Online-8086-Smart-Compiler/compile/',
    );
    expect(compileUrl('http://127.0.0.1:4173/Online-8086-Smart-Compiler/')).toBe(
      'http://127.0.0.1:4173/Online-8086-Smart-Compiler/compile/',
    );
  });

  it('recognises the compiler path in both spellings', () => {
    expect(isCompilePath('/Online-8086-Smart-Compiler/compile/')).toBe(true);
    expect(isCompilePath('/Online-8086-Smart-Compiler/compile')).toBe(true);
    expect(isCompilePath('/Online-8086-Smart-Compiler/')).toBe(false);
  });

  it('does not redirect asset requests', () => {
    expect(isAssetPath('/Online-8086-Smart-Compiler/assets/main-abc.js')).toBe(true);
    expect(isAssetPath('/Online-8086-Smart-Compiler/engine.wasm')).toBe(true);
    expect(isAssetPath('/Online-8086-Smart-Compiler/dev.html')).toBe(true);
    expect(isAssetPath('/Online-8086-Smart-Compiler/compile/')).toBe(false);
  });
});
