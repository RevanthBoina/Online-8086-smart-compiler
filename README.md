# Assembly Lab

A browser-only 8086 assembler and simulator. The **lexer, parser, symbol table and
two-pass assembler** are implemented in Rust. CPU execution and the simulator UI
are not implemented yet; the existing editor and WASM connectivity check remain
in place.

## Status

| Area | Status |
| --- | --- |
| Tokens, source spans and lexical diagnostics | Implemented |
| Labels, DB/DW, operands, addressing and operand-size validation | Implemented |
| Two-pass layout, forward references, symbol table | Implemented |
| Typed assembled instructions and resolved operands | Implemented |
| Instruction byte encoding | Not yet — sizes follow an 8086 encoding model |
| CPU execution, flags, memory, stack, DOS interrupts | Not yet |
| Execution timeline and history | Not yet |
| Monaco error markers and assembler UI | Not yet |
| Browser/WASM ABI | ABI v1 connectivity check preserved |

## Commands

Requirements: Node.js 20+ (22 recommended), npm, Rust stable with Cargo, and the
`wasm32-unknown-unknown` target. There is no backend.

```sh
npm ci
rustup target add wasm32-unknown-unknown
npm run build:wasm       # writes web/public/engine.wasm
npm run dev              # Vite development server
cargo fmt --all -- --check
cargo test               # Rust unit and integration tests
npm test                 # Vitest frontend tests
npm run build            # TypeScript + Vite production build
npx playwright install --with-deps chromium
npm run test:e2e         # browser smoke test (needs the WASM build)
```

`npm run build` succeeds without `engine.wasm`, but the running app reports the
missing module rather than pretending the engine is connected. Build WASM first
for a deployable artifact. `web/public/engine.wasm` is generated and ignored by
Git.

## Repository layout

```text
engine/
  src/
    lib.rs            Public engine API and unchanged WASM ABI v1
    lexer.rs          ASCII tokenizer with byte offsets, lines and columns
    parser.rs         Statements, labels, data, operands and addressing
    instruction.rs    Registers, mnemonics, typed IR, assembled output types
    symbols.rs        Case-insensitive symbol table
    assembler.rs      Layout, validation, resolution and source map
    diagnostics.rs    Stable error codes, severity and source spans
  tests/
    abi.rs            Existing WASM ABI compatibility test
    assembler.rs      Integration tests, including the required programs
web/
  src/                React/Monaco shell and WASM loader (unchanged)
scripts/build-wasm.mjs
.github/workflows/ci.yml
```

## Pipeline

1. **Lexer** — converts source into tokens with spans. Newlines are significant;
   comments run to the end of the line.
2. **Parser** — builds statement items: labels, instructions and `DB`/`DW`
   declarations. Operand expressions remain unresolved at this stage. Syntax
   errors are recovered at line boundaries.
3. **Layout (pass 1)** — walks statements in source order, assigns offsets,
   validates instruction forms and operand widths, and records every label.
   Forward references are possible because labels get addresses before values are
   needed.
4. **Resolution (pass 2)** — evaluates symbols and expressions, checks immediate
   and jump ranges, and produces typed instructions, data entries and a source map.
5. **Result** — `AssemblyResult` exposes diagnostics and symbols even on failure;
   `program` is `Some` only when there are no errors.

The assembler has no browser dependencies. Each diagnostic carries a stable code,
severity, message and one-based line/column span, ready to become Monaco markers.

## Memory and address model

- One flat 64 KiB segment, origin `0000h`; labels are 16-bit segment offsets.
- Code and data appear in source order with **no implicit alignment**.
- The first executable instruction is the entry point (or `0000h` if there is no
  code).
- `OFFSET label`, a bare symbol in an immediate, and a bare symbol in a data
  declaration all resolve to the label's offset.
- Direct memory operands use the absolute 16-bit offset: `[1234h]`, `[msg]`.
- Strings in `DB` are stored as the literal bytes; no NUL terminator is appended.
- `?` reserves space but marks the value as uninitialized in the assembled data.
- A label on a data declaration has `SymbolKind::Data` and the declaration's total
  byte size. A code label has `SymbolKind::Label` and size zero.

## Supported language

### Registers

- 8-bit: `AL AH BL BH CL CH DL DH`
- 16-bit: `AX BX CX DX SI DI BP SP`
- Segment: `CS DS ES SS`

`IP` is a CPU register but cannot be used as an instruction operand. 32-bit and
64-bit register names are rejected explicitly.

### Instructions

`MOV ADD ADC SUB SBB INC DEC MUL IMUL DIV IDIV CMP NEG AND OR XOR NOT SHL SHR SAR
ROL ROR JMP JE JZ JNE JNZ JC JNC JO JNO JS JNS LOOP PUSH POP CALL RET NOP HLT INT`

Supported forms:

- Register/immediate and register/memory transfers and arithmetic.
- Byte and word memory operands with `BYTE PTR` / `WORD PTR` where the width is
  otherwise ambiguous.
- Segment-register `MOV` (except loading `CS`), `PUSH`, and `POP`.
- One-operand `MUL`, `IMUL`, `DIV`, `IDIV`, `NEG`, `NOT`.
- Shifts/rotates with a count of `1` or `CL` only, as on the 8086.
- Near `JMP`/`CALL` to labels, 16-bit registers and word memory; conditional
  jumps and `LOOP` use an 8-bit displacement.
- `RET` with no operand or a 16-bit byte count.
- `INT` with a constant 8-bit vector.

### Directives and data

```asm
count  DB 10
values DW 1000, -2, ?
msg    DB 'Hi', 13, 10, 0
ptr    DW OFFSET msg
```

`DB`/`DW` accept multiple comma-separated values, signed integers, quoted ASCII
strings (`DB` only), `?`, and a single symbol expression.

### Operands and literals

- Decimal `100`, hex suffix `1234h`/`0FFFFh`, hex prefix `0x1234`, binary `1010b`.
- A suffixed hex literal must begin with a decimal digit (`0FFh`, not `FFh`).
- Optional unary sign on numeric immediates/data values. Character literals are
  not supported; quoted text is only valid in `DB` declarations.
- Registers, immediates, direct memory and based/indexed memory:
  `[BX]`, `[BP]`, `[SI]`, `[DI]`, `[BX+SI]`, `[BX+DI]`, `[BP+SI]`, `[BP+DI]`,
  plus an optional constant or symbol displacement.
- One symbol plus a constant addend per expression, e.g. `[BX+msg+2]`,
  `OFFSET table + 4`.
- `BYTE PTR` and `WORD PTR`, with or without brackets for a direct symbol.

Invalid address registers (`AX`, `CX`, `DX`, `SP`, segments, 8-bit registers),
invalid combinations, multiple base/index registers, and more than one symbol are
rejected.

## Instruction size model

Machine-code bytes are not emitted yet, but every instruction has a deterministic
size used for addresses and jump validation:

- Register/ModR/M forms follow 8086 encodings. Direct memory reserves `disp16`;
  based/indexed memory uses no displacement for zero except `[BP]` (which uses
  `disp8=0`), `disp8` when a constant fits, otherwise `disp16`.
- Symbolic displacements always reserve `disp16`, so forward references never
  change instruction size.
- `MOV r16, imm16` is 3 bytes; `MOV r8, imm8` is 2; memory-immediate forms add the
  immediate width.
- Arithmetic/logic immediates use `imm8` for word operations when the value is
  `-128..127`, otherwise `imm16`.
- `INC`/`DEC` 16-bit registers are 1 byte; other register/memory forms are 2 + EA.
- Direct near `JMP`/`CALL` are 3 bytes; indirect forms are 2 + EA; conditional
  jumps and `LOOP` are 2 bytes.
- Accumulator-specific short encodings (for example `A0`–`A3` for direct memory
  moves and `04`/`05` arithmetic immediates) are **not** used. Encoding must
  preserve this size model.

The 64 KiB limit is enforced with `E3011`.

## Structured result

```rust
pub struct AssemblyResult {
    pub program: Option<AssembledProgram>,
    pub symbols: Vec<SymbolInfo>,
    pub diagnostics: Vec<Diagnostic>,
}

pub struct AssembledProgram {
    pub origin: u16,
    pub entry: u16,
    pub instructions: Vec<AssembledInstruction>, // address, size, mnemonic, resolved operands, span
    pub data: Vec<AssembledData>,                // address, size, directive, resolved values
    pub source_map: Vec<SourceMapEntry>,          // address, size, kind, source span
}
```

`ResolvedOperand::Memory` includes the width, base/index registers, displacement,
direct address (for `[disp16]`), and default segment (`SS` for `BP`-based
addresses, otherwise `DS`). A `SymbolInfo` includes its address, kind, byte size
and definition span.

Diagnostics are sorted by source position and deduplicated. Error-code families:

- `E1xxx`: lexer errors (strings, escapes, numbers, characters).
- `E2xxx`: syntax errors (operands, brackets, commas, labels, empty declarations).
- `E3xxx`: instruction/operand/address/size/range errors.
- `E4xxx`: symbols, jumps, directives and data values.

Unsupported real instructions (for example `XCHG`, `LEA`, `TEST`, `JA`, `SAL`)
report `E3002`, while unknown mnemonics report `E3001`, so typos and missing
features stay distinguishable.

## Known limitations

- No CPU execution yet; this phase is assembler-only.
- No machine-code/byte image yet. Sizes and typed operands are available.
- `ORG`, `EQU`, `DUP`, `ALIGN`, `END`, `.MODEL`, `SEGMENT`, `ASSUME` and other
  directive/linker constructs are rejected explicitly (`E4005`). The flat layout
  is fixed at origin zero.
- Segment override prefixes (`ES:[BX]`) are rejected (`E3009`).
- Far calls/returns, `SHORT`/`NEAR`/`FAR` qualifiers, 186+ forms such as
  `PUSH immediate`, two-operand `IMUL`, and shift counts other than `1`/`CL` are
  rejected.
- One statement per line; labels require a colon. Labels may share a line with
  their statement.
- Only ASCII source/string bytes are supported.
- `POP CS` is accepted because it exists on the 8086, although it is unusual and
  not portable to later CPUs.
- The assembler is not exposed through the WASM boundary or wired into the UI yet;
  the existing ABI v1 connectivity check still works. The structured Rust result
  is the integration boundary for the next phase.
- Playwright is configured but not run in this environment because browser
  downloads are blocked here.

## WASM and frontend

The frontend still loads `engine.wasm` from the app's own static files, calls
`engine_abi_version()`, and displays a clear failure if the module is missing or
incompatible. Monaco is bundled locally, and the app remains fully static with no
backend. The assembler and future CPU will be surfaced through a versioned,
JSON-aware WASM API in the next phase rather than adding browser APIs to the
engine.

## CI

`.github/workflows/ci.yml` runs, on pushes and pull requests:

- `cargo fmt --all -- --check`
- `cargo test --workspace`
- `cargo build --release --target wasm32-unknown-unknown -p assembly-engine`
- `npm ci`, `npm run build:wasm`, `npm test`, `npm run build`
