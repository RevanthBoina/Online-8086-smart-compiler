/** Starter programs. Each one is valid for the current assembler/interpreter. */

export type Example = {
  id: string;
  name: string;
  description: string;
  source: string;
};

export const examples: Example[] = [
  {
    id: 'sum',
    name: 'Add two numbers',
    description: 'The canonical first program: AX = 000F.',
    source: `; Add two numbers and keep the result
MOV AX, 5
MOV BX, 10
ADD AX, BX
MOV CX, AX

HLT
`,
  },
  {
    id: 'flags',
    name: 'Carry and overflow',
    description: 'Watch CF, PF, AF and ZF change as AX wraps around.',
    source: `; 0FFFFh + 1 wraps to zero and sets every carry-style flag
MOV AX, 0FFFFh
ADD AX, 1

; Signed overflow: 7FFFh + 1 becomes "negative"
MOV BX, 7FFFh
ADD BX, 1

HLT
`,
  },
  {
    id: 'loop',
    name: 'Count with LOOP',
    description: 'A real CX-driven loop: AX counts to 5.',
    source: `; Count from 0 to 5 using LOOP
MOV CX, 5
MOV AX, 0

again:
INC AX
LOOP again

HLT
`,
  },
  {
    id: 'memory',
    name: 'Read and write memory',
    description: 'Store a word in memory, read it back, then inspect the bytes.',
    source: `; Words are little-endian in memory
value: DW 1234h
message: DB 'Hi', 0

MOV AX, [value]
MOV BX, 0100h
MOV WORD PTR [BX], AX
MOV AL, [message]

HLT
`,
  },
  {
    id: 'conditional',
    name: 'Compare and branch',
    description: 'CMP plus a conditional jump picks the larger value.',
    source: `; Keep the larger of AX and BX in CX
MOV AX, 9
MOV BX, 4
CMP AX, BX
JA larger
MOV CX, BX
JMP done

larger:
MOV CX, AX

done:
HLT
`,
  },
  {
    id: 'bytes',
    name: 'Byte arithmetic',
    description: 'Byte registers update their 16-bit parents.',
    source: `; Byte operations only touch their half of the word
MOV AX, 1234h
MOV AL, 56h
MOV AH, 78h
ADD AL, 10h

HLT
`,
  },
];

/** Read a `?src=` query parameter, used for shareable source links. */
export function sourceFromLocation(search: string): string | null {
  if (!search || search.length < 2) return null;
  const params = new URLSearchParams(search);
  const value = params.get('src');
  return value && value.trim().length > 0 ? value : null;
}

export const defaultExample = examples[0];

export const DEFAULT_SOURCE = defaultExample.source;
