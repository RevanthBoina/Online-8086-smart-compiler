/**
 * Monaco registration for the 8086 assembly dialect understood by the Rust
 * assembler: tokens, brackets, hover and completion.
 */
import type * as Monaco from 'monaco-editor/esm/vs/editor/editor.api';

export const LANGUAGE_ID = 'asm8086';

const MNEMONICS = [
  'MOV',
  'ADD',
  'ADC',
  'SUB',
  'SBB',
  'CMP',
  'INC',
  'DEC',
  'NEG',
  'NOT',
  'AND',
  'OR',
  'XOR',
  'MUL',
  'IMUL',
  'DIV',
  'IDIV',
  'SHL',
  'SHR',
  'SAR',
  'SAL',
  'ROL',
  'ROR',
  'RCL',
  'RCR',
  'JMP',
  'JE',
  'JZ',
  'JNE',
  'JNZ',
  'JA',
  'JAE',
  'JB',
  'JBE',
  'JC',
  'JNC',
  'JG',
  'JGE',
  'JL',
  'JLE',
  'JO',
  'JNO',
  'JS',
  'JNS',
  'JP',
  'JNP',
  'JNBE',
  'JNA',
  'JNAE',
  'JNB',
  'JNLE',
  'JNL',
  'JNGE',
  'JNG',
  'JPE',
  'JPO',
  'JCXZ',
  'LOOP',
  'LOOPE',
  'LOOPZ',
  'LOOPNE',
  'LOOPNZ',
  'PUSH',
  'POP',
  'CALL',
  'RET',
  'NOP',
  'HLT',
  'INT',
];

let executedMnemonics = new Set<string>();
/** The runtime is authoritative; aliases remain generic assembly suggestions. */
export function setExecutedMnemonics(mnemonics: string[]) {
  executedMnemonics = new Set(mnemonics);
}

const REGISTERS = [
  'AX',
  'BX',
  'CX',
  'DX',
  'SI',
  'DI',
  'BP',
  'SP',
  'IP',
  'CS',
  'DS',
  'ES',
  'SS',
  'AH',
  'AL',
  'BH',
  'BL',
  'CH',
  'CL',
  'DH',
  'DL',
];

// Only the directives the assembler accepts: DUP, ORG, EQU, ALIGN and END are
// rejected with E4005, so offering them here would be a lie.
const DIRECTIVES = ['DB', 'DW', 'BYTE', 'WORD', 'PTR', 'OFFSET'];

// Every mnemonic above has an entry, and `mnemonicsHaveHoverHelp` fails the
// Vitest suite if one is added without help text.
const HOVERS: Record<string, string> = {
  SHL: 'SHL dest, count — shift left; the count is 1 or CL, as on the 8086.',
  SHR: 'SHR dest, count — logical shift right; the count is 1 or CL.',
  SAR: 'SAR dest, count — arithmetic shift right; the count is 1 or CL.',
  ROL: 'ROL dest, count — rotate left through the top bit into CF.',
  ROR: 'ROR dest, count — rotate right through the low bit into CF.',
  RCL: 'RCL dest, count — rotate left through CF.',
  RCR: 'RCR dest, count — rotate right through CF.',
  PUSH: 'PUSH src — SS:SP = SS:SP - 2, then store a word. PUSH SP stores the decremented value.',
  POP: 'POP dst — load a word from SS:SP, then SS:SP = SS:SP + 2. POP CS faults at run time.',
  CALL: 'CALL target — push the return offset and jump. Near calls only.',
  RET: 'RET [bytes] — pop the return offset, then optionally discard bytes of arguments.',
  INT: 'INT vector — INT 21h supports DOS functions 02h, 09h and 4Ch only.',
  MUL: 'MUL src — unsigned AX = AL × src (byte) or DX:AX = AX × src (word).',
  IMUL: 'IMUL src — signed multiply with the same implicit operands as MUL.',
  DIV: 'DIV src — unsigned divide DX:AX (or AX) by src. Faults on a zero divisor or quotient overflow.',
  IDIV: 'IDIV src — signed divide with the same fault conditions as DIV.',
  SAL: 'SAL — an alias for SHL; the 8086 treats them identically.',
  JZ: 'JZ — a synonym for JE: jump if ZF = 1.',
  JNZ: 'JNZ — a synonym for JNE: jump if ZF = 0.',
  JC: 'JC — a synonym for JB: jump if CF = 1.',
  JNC: 'JNC — a synonym for JAE: jump if CF = 0.',
  JNBE: 'JNBE — a synonym for JA (not below or equal).',
  JNA: 'JNA — a synonym for JBE (not above).',
  JNAE: 'JNAE — a synonym for JB (not above or equal).',
  JNB: 'JNB — a synonym for JAE (not below).',
  JNLE: 'JNLE — a synonym for JG (not less or equal).',
  JNL: 'JNL — a synonym for JGE (not less).',
  JNGE: 'JNGE — a synonym for JL (not greater or equal).',
  JNG: 'JNG — a synonym for JLE (not greater).',
  JPE: 'JPE — a synonym for JP: jump if PF = 1 (parity even).',
  JPO: 'JPO — a synonym for JNP: jump if PF = 0 (parity odd).',
  LOOPZ: 'LOOPZ — a synonym for LOOPE.',
  LOOPNZ: 'LOOPNZ — a synonym for LOOPNE.',
  MOV: 'MOV dest, src — copy a value. Loading CS is rejected.',
  ADD: 'ADD dest, src — dest = dest + src. Sets CF, PF, AF, ZF, SF, OF.',
  ADC: 'ADC dest, src — dest = dest + src + CF.',
  SUB: 'SUB dest, src — dest = dest - src.',
  SBB: 'SBB dest, src — dest = dest - src - CF.',
  CMP: 'CMP a, b — sets flags from a - b without storing the result.',
  INC: 'INC dest — dest + 1. CF is preserved.',
  DEC: 'DEC dest — dest - 1. CF is preserved.',
  NEG: 'NEG dest — two’s complement, i.e. 0 - dest.',
  NOT: 'NOT dest — bitwise complement. Flags are preserved.',
  AND: 'AND dest, src — logical AND. CF, OF and AF are cleared.',
  OR: 'OR dest, src — logical OR. CF, OF and AF are cleared.',
  XOR: 'XOR dest, src — logical XOR. CF, OF and AF are cleared.',
  JMP: 'JMP target — unconditional near jump.',
  JE: 'JE / JZ — jump if ZF = 1.',
  JNE: 'JNE / JNZ — jump if ZF = 0.',
  JA: 'JA / JNBE — jump if CF = 0 and ZF = 0 (unsigned above).',
  JAE: 'JAE / JNB / JNC — jump if CF = 0.',
  JB: 'JB / JNAE / JC — jump if CF = 1.',
  JBE: 'JBE / JNA — jump if CF = 1 or ZF = 1.',
  JG: 'JG / JNLE — signed greater: ZF = 0 and SF = OF.',
  JGE: 'JGE / JNL — signed greater or equal: SF = OF.',
  JL: 'JL / JNGE — signed less: SF ≠ OF.',
  JLE: 'JLE / JNG — signed less or equal: ZF = 1 or SF ≠ OF.',
  JO: 'JO — jump if OF = 1.',
  JNO: 'JNO — jump if OF = 0.',
  JS: 'JS — jump if SF = 1.',
  JNS: 'JNS — jump if SF = 0.',
  JP: 'JP / JPE — jump if PF = 1.',
  JNP: 'JNP / JPO — jump if PF = 0.',
  JCXZ: 'JCXZ target — jump if CX = 0. Flags are unaffected.',
  LOOP: 'LOOP target — CX = CX - 1, jump while CX ≠ 0.',
  LOOPE: 'LOOPE / LOOPZ — like LOOP, jumps only while ZF = 1.',
  LOOPNE: 'LOOPNE / LOOPNZ — like LOOP, jumps only while ZF = 0.',
  HLT: 'HLT — stop execution. The session becomes Halted.',
  NOP: 'NOP — do nothing for one step.',
  DB: 'DB — declare bytes. Accepts numbers, strings and ? reservations.',
  DW: 'DW — declare 16-bit words (little-endian in memory).',
  OFFSET: 'OFFSET symbol — the 16-bit address of a label.',
  CF: 'CF — Carry flag: unsigned carry out / borrow in.',
  PF: 'PF — Parity flag: even number of set bits in the low byte.',
  AF: 'AF — Auxiliary carry out of bit 3.',
  ZF: 'ZF — Zero flag.',
  SF: 'SF — Sign flag (top bit of the result).',
  OF: 'OF — Overflow flag: signed overflow.',
};

export const ASSEMBLY_MNEMONICS: readonly string[] = MNEMONICS;
export const MNEMONIC_HOVERS: Readonly<Record<string, string>> = HOVERS;

let registered = false;

export function registerAssemblyLanguage(monaco: typeof Monaco): void {
  if (
    registered ||
    monaco.languages.getLanguages().some((language) => language.id === LANGUAGE_ID)
  ) {
    registered = true;
    return;
  }
  registered = true;

  monaco.languages.register({
    id: LANGUAGE_ID,
    extensions: ['.asm'],
    aliases: ['8086 Assembly', 'asm8086'],
  });

  monaco.languages.setLanguageConfiguration(LANGUAGE_ID, {
    comments: { lineComment: ';' },
    // The lexer has no parentheses: `(1+2)` is a syntax error, so the editor
    // must not insert them for the user either.
    brackets: [['[', ']']],
    autoClosingPairs: [
      { open: '[', close: ']' },
      { open: "'", close: "'" },
    ],
    surroundingPairs: [
      { open: '[', close: ']' },
      { open: "'", close: "'" },
    ],
  });

  monaco.languages.setMonarchTokensProvider(LANGUAGE_ID, {
    ignoreCase: true,
    defaultToken: '',
    tokenizer: {
      root: [
        [/;.*$/, 'comment'],
        [/'[^']*'/, 'string'],
        [/'[^']*$/, 'string.invalid'],
        [
          /\b(?:MOV|ADD|ADC|SUB|SBB|CMP|INC|DEC|NEG|NOT|AND|OR|XOR|MUL|IMUL|DIV|IDIV|SHL|SHR|SAR|SAL|ROL|ROR|RCL|RCR|JMP|JE|JZ|JNE|JNZ|JA|JAE|JB|JBE|JC|JNC|JG|JGE|JL|JLE|JO|JNO|JS|JNS|JP|JNP|JNBE|JNA|JNAE|JNB|JNLE|JNL|JNGE|JNG|JPE|JPO|JCXZ|LOOP|LOOPE|LOOPZ|LOOPNE|LOOPNZ|PUSH|POP|CALL|RET|NOP|HLT|INT)\b/i,
          'keyword',
        ],
        [/\b(?:DB|DW|BYTE|WORD|PTR|OFFSET|DUP)\b/i, 'keyword.directive'],
        [
          /\b(?:AX|BX|CX|DX|SI|DI|BP|SP|IP|CS|DS|ES|SS|AH|AL|BH|BL|CH|CL|DH|DL)\b/i,
          'variable.predefined',
        ],
        [/\b(?:CF|PF|AF|ZF|SF|OF)\b/i, 'constant.character'],
        [/\b0x[0-9a-f]+\b/i, 'number.hex'],
        [/\b[0-9][0-9a-f]*h\b/i, 'number.hex'],
        [/\b[01]+b\b/i, 'number.binary'],
        [/\b\d+\b/, 'number'],
        [/\b[A-Za-z_][\w]*:/, 'type.identifier'],
        [/\b[A-Za-z_][\w]*\b/, 'identifier'],
        [/[[\]{}()]/, 'delimiter.bracket'],
        [/[+-]/, 'operator'],
        [/[,]/, 'delimiter'],
      ],
    },
  });

  monaco.languages.registerHoverProvider(LANGUAGE_ID, {
    provideHover(model, position) {
      const word = model.getWordAtPosition(position);
      if (!word) return null;
      const key = word.word.toUpperCase();
      const contents = HOVERS[key];
      if (!contents) return null;
      if (key.length === 2 && REGISTERS.includes(key)) return null;
      return {
        range: {
          startLineNumber: position.lineNumber,
          startColumn: word.startColumn,
          endLineNumber: position.lineNumber,
          endColumn: word.endColumn,
        },
        contents: [{ value: `**${key}**` }, { value: contents }],
      };
    },
  });

  monaco.languages.registerCompletionItemProvider(LANGUAGE_ID, {
    provideCompletionItems(model, position) {
      const word = model.getWordUntilPosition(position);
      const range = {
        startLineNumber: position.lineNumber,
        endLineNumber: position.lineNumber,
        startColumn: word.startColumn,
        endColumn: word.endColumn,
      };
      const suggestions: Monaco.languages.CompletionItem[] = [
        ...MNEMONICS.map((mnemonic) => ({
          label: mnemonic,
          kind: monaco.languages.CompletionItemKind.Keyword,
          insertText: mnemonic,
          range,
          detail: executedMnemonics.has(mnemonic) ? 'executed by the interpreter' : '8086 mnemonic',
          documentation: HOVERS[mnemonic],
        })),
        ...REGISTERS.map((register) => ({
          label: register,
          kind: monaco.languages.CompletionItemKind.Variable,
          insertText: register,
          range,
          detail: 'register',
        })),
        ...DIRECTIVES.map((directive) => ({
          label: directive,
          kind: monaco.languages.CompletionItemKind.Keyword,
          insertText: directive,
          range,
          detail: 'directive',
        })),
      ];
      return { suggestions };
    },
  });
}
