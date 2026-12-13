import { describe, expect, it } from 'vitest';
import { ASSEMBLY_MNEMONICS, MNEMONIC_HOVERS } from './assemblyLanguage';

/**
 * The editor's completion list is hand-maintained, so these tests tie it to
 * facts that come from the Rust engine and to itself.
 */
describe('assembly language tables', () => {
  it('offers hover help for every mnemonic it completes', () => {
    const missing = ASSEMBLY_MNEMONICS.filter((mnemonic) => !MNEMONIC_HOVERS[mnemonic]);
    expect(missing).toEqual([]);
  });

  it('has no duplicate mnemonics', () => {
    expect(new Set(ASSEMBLY_MNEMONICS).size).toBe(ASSEMBLY_MNEMONICS.length);
  });

  it('does not offer directives the assembler rejects', () => {
    // ORG, EQU, ALIGN, END, DUP and .MODEL all report E4005/E2007.
    for (const rejected of ['DUP', 'ORG', 'EQU', 'ALIGN', 'END', '.MODEL']) {
      expect(ASSEMBLY_MNEMONICS).not.toContain(rejected);
    }
  });
});
