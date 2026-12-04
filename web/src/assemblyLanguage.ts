/**
 * Monaco registration for the 8086 assembly dialect understood by the Rust
 * assembler: tokens, brackets, hover and completion.
 */
import type * as Monaco from 'monaco-editor';

export const LANGUAGE_ID = 'asm8086';

const MNEMONICS = [
  'MOV', 'ADD', 'ADC', 'SUB', 'SBB', 'CMP', 'INC', 'DEC', 'NEG', 'NOT',
  'AND', 'OR', 'XOR', 'MUL', 'IMUL', 'DIV', 'IDIV',
  'SHL', 'SHR', 'SAR', 'SAL', 'ROL', 'ROR', 'RCL', 'RCR',
  'JMP', 'JE', 'JZ', 'JNE', 'JNZ', 'JA', 'JAE', 'JB', 'JBE', 'JC', 'JNC',
  'JG', 'JGE', 'JL', 'JLE', 'JO', 'JNO', 'JS', 'JNS', 'JP', 'JNP',
  'JNBE', 'JNA', 'JNAE', 'JNB', 'JNLE', 'JNL', 'JNGE', 'JNG', 'JPE', 'JPO',
  'JCXZ', 'LOOP', 'LOOPE', 'LOOPZ', 'LOOPNE', 'LOOPNZ',
  'PUSH', 'POP', 'CALL', 'RET', 'NOP', 'HLT', 'INT',
];

/** Mnemonics the interpreter actually executes (see engine_supported_mnemonics). */
export const EXECUTED_MNEMONICS = [
  'MOV', 'ADD', 'ADC', 'SUB', 'SBB', 'CMP', 'INC', 'DEC', 'NEG', 'NOT',
  'AND', 'OR', 'XOR', 'NOP', 'HLT', 'JMP', 'JE', 'JNE', 'JA', 'JBE', 'JC',
  'JNC', 'JG', 'JGE', 'JL', 'JLE', 'JP', 'JNP', 'JO', 'JNO', 'JS', 'JNS',
  'JCXZ', 'LOOP', 'LOOPE', 'LOOPNE',
];

const REGISTERS = [
  'AX', 'BX', 'CX', 'DX', 'SI', 'DI', 'BP', 'SP', 'IP',
  'CS', 'DS', 'ES', 'SS',
  'AH', 'AL', 'BH', 'BL', 'CH', 'CL', 'DH', 'DL',
];

const DIRECTIVES = ['DB', 'DW', 'BYTE', 'WORD', 'PTR', 'OFFSET', 'DUP'];

const HOVERS: Record<string, string> = {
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

let registered = false;

export function registerAssemblyLanguage(monaco: typeof Monaco): void {
  if (registered || monaco.languages.getLanguages().some(language => language.id === LANGUAGE_ID)) {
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
    brackets: [['[', ']'], ['(', ')']],
    autoClosingPairs: [
      { open: '[', close: ']' },
      { open: '(', close: ')' },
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
        [/\b(?:AX|BX|CX|DX|SI|DI|BP|SP|IP|CS|DS|ES|SS|AH|AL|BH|BL|CH|CL|DH|DL)\b/i, 'variable.predefined'],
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
      const executed = new Set(EXECUTED_MNEMONICS);
      const suggestions: Monaco.languages.CompletionItem[] = [
        ...MNEMONICS.map(mnemonic => ({
          label: mnemonic,
          kind: monaco.languages.CompletionItemKind.Keyword,
          insertText: mnemonic,
          range,
          detail: executed.has(mnemonic) ? 'executed by the interpreter' : 'assembles; not executed yet',
          documentation: HOVERS[mnemonic],
        })),
        ...REGISTERS.map(register => ({
          label: register,
          kind: monaco.languages.CompletionItemKind.Variable,
          insertText: register,
          range,
          detail: 'register',
        })),
        ...DIRECTIVES.map(directive => ({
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
