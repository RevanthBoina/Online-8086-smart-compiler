# Assembly Lab

A browser-only 8086 assembler and simulator. The **lexer, parser, symbol table,
two-pass assembler and a stepwise CPU interpreter** are implemented in Rust.
Assembled instructions execute directly as typed IR — machine-code bytes are still
not emitted. The editor, Monaco shell and WASM connectivity check remain in place,
and the interpreter is not wired into the UI yet.

## Status

| Area | Status |
| --- | --- |
| Tokens, source spans and lexical diagnostics | Implemented |
| Labels, DB/DW, operands, addressing and operand-size validation | Implemented |
| Two-pass layout, forward references, symbol table | Implemented |
| Typed assembled instructions and resolved operands | Implemented |
| Instruction byte encoding | Not yet — sizes follow an 8086 encoding model |
| Register file, flags and 1 MiB segmented memory | Implemented |
| Stepwise interpreter (arithmetic, logic, MOV, jumps, loops) | Implemented subset |
| Stack, procedure calls, DOS interrupts, shifts/rotates, MUL/DIV | Not yet (explicit runtime faults) |
| Execution timeline and history | `ExecutionSession` history; UI not yet |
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
    registers.rs      Register file with byte-half read/write semantics
    flags.rs          Status flags and width-aware flag computation
    memory.rs         1 MiB memory, address translation and change log
    cpu.rs            CPU state, fetch loop and step recording
    execute.rs        Per-mnemonic execution semantics
    execution.rs      Execution sessions, step budget, faults, history
  tests/
    abi.rs            Existing WASM ABI compatibility test
    assembler.rs      Integration tests, including the required programs
    execution.rs      Interpreter and execution-session integration tests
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
6. **Execution** — `ExecutionSession` wraps a `Cpu` built from the assembled
   program and executes one instruction at a time, recording before/after state.

The assembler and interpreter have no browser dependencies. Each diagnostic carries a stable code,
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

At execution time the interpreter places that 64 KiB image inside a full 1 MiB
address space:

- `CS DS ES SS` all start at `0000h`, so logical offsets and assembled offsets
  coincide until a program writes a segment register.
- The physical address is `((segment << 4) + offset) & 0FFFFFh`, so segment
  arithmetic wraps at the 1 MiB boundary.
- Program bytes are copied into memory at their assembled offsets; every other
  byte is zero. A `?` reservation therefore reads back as zero rather than as an
  error.
- Words are little-endian, and the second byte of a word access wraps within the
  16-bit offset (`[0FFFFh]` word writes `FFFFh` and `0000h`).

## Supported language

### Registers

- 8-bit: `AL AH BL BH CL CH DL DH`
- 16-bit: `AX BX CX DX SI DI BP SP`
- Segment: `CS DS ES SS`

`IP` is a CPU register but cannot be used as an instruction operand. 32-bit and
64-bit register names are rejected explicitly.

### Instructions

`MOV ADD ADC SUB SBB INC DEC MUL IMUL DIV IDIV CMP NEG AND OR XOR NOT SHL SHR SAR
SAL ROL ROR RCL RCR JMP JA JAE JB JBE JE JNE JG JGE JL JLE JC JNC JO JNO JS JNS JP
JNP JCXZ LOOP LOOPE LOOPNE PUSH POP CALL RET NOP HLT INT`

`SAL` is an alias for `SHL`; it assembles to `Mnemonic::Shl` while the original
source text is preserved.

Conditional jumps accept every 8086 synonym and normalise to one canonical
mnemonic, so `JZ`/`JNZ`/`JE`/`JNE` and the aliases below are interchangeable:

| Canonical | Aliases |
| --- | --- |
| `JE` | `JZ` |
| `JNE` | `JNZ` |
| `JA` | `JNBE` |
| `JAE` | `JNB`, `JNC` |
| `JB` | `JNAE`, `JC` |
| `JBE` | `JNA` |
| `JG` | `JNLE` |
| `JGE` | `JNL` |
| `JL` | `JNGE` |
| `JLE` | `JNG` |
| `JP` | `JPE` |
| `JNP` | `JPO` |
| `JO` | — |
| `JNO` | — |
| `JS` | — |
| `JNS` | — |

Supported forms:

- Register/immediate and register/memory transfers and arithmetic.
- Byte and word memory operands with `BYTE PTR` / `WORD PTR` where the width is
  otherwise ambiguous.
- Segment-register `MOV` (except loading `CS`), `PUSH`, and `POP`.
- One-operand `MUL`, `IMUL`, `DIV`, `IDIV`, `NEG`, `NOT`.
- Shifts/rotates with a count of `1` or `CL` only, as on the 8086. Any other
  literal, and any symbolic count, is rejected with `E3002`; `CL` is the only
  count register.
- Near `JMP`/`CALL` to labels, 16-bit registers and word memory; conditional
  jumps, `JCXZ` and the `LOOP` family use an 8-bit displacement.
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
size used for addresses, jump validation **and** `IP` advancement during
execution:

- Register/ModR/M forms follow 8086 encodings. Direct memory reserves `disp16`;
  based/indexed memory uses no displacement for zero except `[BP]` (which uses
  `disp8=0`), `disp8` when a constant fits, otherwise `disp16`.
- Symbolic displacements always reserve `disp16`, so forward references never
  change instruction size.
- `MOV r16, imm16` is 3 bytes; `MOV r8, imm8` is 2; memory-immediate forms add the
  immediate width.
- Arithmetic/logic immediates are as wide as the operation: a byte operation
  reserves `imm8`, a word operation reserves `imm16`. The 8086's sign-extended
  `83 /r ib` short form is **not** modelled, so `SUB AX, 1` is 4 bytes
  (`2 + 2`) while `SUB AL, 1` is 3 bytes. This keeps every word-immediate size
  independent of the value, which also means a forward-referenced constant can
  never change the layout.
- `INC`/`DEC` 16-bit registers are 1 byte; other register/memory forms are 2 + EA.
- Direct near `JMP`/`CALL` are 3 bytes; indirect forms are 2 + EA; conditional
  jumps and `LOOP` are 2 bytes.
- Accumulator-specific short encodings (for example `A0`–`A3` for direct memory
  moves and `04`/`05` arithmetic immediates) are **not** used. Encoding must
  preserve this size model.

The 64 KiB limit is enforced with `E3011`.

### Changes from the assembler-only phase

The assembler corrections in the execution phase changed a few observable
behaviours; programs written against the earlier size model may need updating:

- **Word arithmetic immediates are full width.** `ADD AX, 1`, `SUB AX, 1`,
  `CMP CX, 10` and `ADC DX, -1` are now `2 + 2 = 4` bytes. Previously a value in
  `-128..127` reserved a single byte. Program A therefore lays out as
  `MOV AL,3` (3), `ADD AL,4` (3), `MOV BL,2` (2), `SUB AX,0001h` (4), `HLT` (1).
- **Shift/rotate counts are restricted.** Only the literal `1` or the register
  `CL` compile. `SHL AX, 2` and `SHL AX, OFFSET one` are rejected with
  `UNSUPPORTED_FORM` (`E3009`) instead of producing an immediate count.
- **`SAL` is accepted** as an alias of `SHL`; its source text is preserved.
- **The conditional-jump set is complete.** `JA JBE JG JGE JL JLE JP JNP JCXZ
  LOOPE LOOPNE` and all their synonyms assemble, as do `RCL`/`RCR`.
- **`E3002` is narrower.** Real instructions that are still unimplemented
  (`XCHG`, `LEA`, `TEST`, …) report `E3002`; valid forms used incorrectly report
  `E3004`/`E3009`.

## Execution model

The interpreter consumes `AssembledProgram` directly, so registered addresses,
declared widths and resolved operands are already fixed by the assembler. A
session starts from the program entry point with:

| Register | Initial value |
| --- | --- |
| `AX BX CX DX SI DI BP` | `0000h` |
| `CS DS ES SS` | `0000h` |
| `SP` | `FFFEh` |
| `IP` | program entry (first instruction, or `0000h`) |
| Flags | all clear |

Executed subset (everything else the assembler accepts faults at run time):

- `NOP`, `HLT`.
- `MOV` between registers, from an immediate, to/from memory, and into `DS`,
  `ES`, `SS`. Writing `CS` is rejected at assembly time (`E3009`); a program built
  by hand still faults with `InvalidRegisterWrite` instead of corrupting state.
- `ADD ADC SUB SBB CMP AND OR XOR` with register, memory and immediate sources.
- `INC`, `DEC`, `NEG`, `NOT`.
- `JMP` (direct near), all `Jcc` variants listed above, `JCXZ`, `LOOP`,
  `LOOPE`, `LOOPNE`.

Deliberately **not** executed yet: shifts/rotates (`SHL`, `SHR`, `SAR`, `ROL`,
`ROR`, `RCL`, `RCR`), `MUL`, `IMUL`, `DIV`, `IDIV`, `PUSH`, `POP`, `CALL`,
`RET` and `INT`. They assemble successfully and then produce
`RuntimeFault::UnsupportedInstruction { mnemonic, address }`. No stack frame or
interrupt table exists yet, so `SP` starts at `FFFEh` for a later `PUSH` phase.

Flag rules:

| Instruction | `CF` | `OF` | `AF` | `SF` `ZF` `PF` |
| --- | --- | --- | --- | --- |
| `ADD ADC SUB SBB CMP NEG` | set | set | set | set |
| `AND OR XOR NOT` (logic) | cleared | cleared | cleared | set (`NOT` preserves all) |
| `INC DEC` | preserved | set | set | set |
| `MOV`, jumps, `LOOP` family | preserved | preserved | preserved | preserved |

`AF` is the carry/borrow out of bit 3; `PF` is set when the low result byte has
even parity; `SF`/`ZF`/`PF` are computed from the operation width, so a byte
operation never consults the upper half of the register. `NEG 0` leaves `CF`
clear, matching `0 - 0`. `CMP` computes flags exactly like `SUB` but writes no
result. Logical results never consult an earlier flag value.

### Stepping and history

```rust
use assembly_engine::{assemble, ExecutionSession, ExecutionStatus};

let result = assemble("MOV AX, 3\nADD AX, 4\nHLT");
let mut session = ExecutionSession::new(result.program.unwrap());

let record = session.step().unwrap();          // one instruction
println!("{:?} -> AX={:X}", record.instruction.mnemonic, record.registers_after.ax);

let status = session.run(1_000_000);           // until HLT, fault or budget
assert_eq!(status, ExecutionStatus::Halted);
```

`StepRecord` holds the instruction, its address, `ip_before`/`ip_after`, the full
`Registers` and `Flags` before and after, and the physical `MemoryChange` list
(address, before, after) that the instruction actually wrote. `ExecutionSession`
keeps these records in `history()`, exposes `registers()`, `flags()`, `memory()`,
`ip()`, `step_count()` and `status()`, and stores the first `RuntimeFault` in
`fault()`.

`ExecutionStatus` is one of `Ready` (nothing executed), `Running`, `Halted`,
`Faulted` or `StepLimitReached`. `run(max_steps)` executes at most `max_steps`
more instructions and stops early on `HLT` or a fault; `run(0)` reports
`StepLimitReached` without executing anything, and stepping a finished session
returns `RuntimeFault::ExecutionFinished`. A hard ceiling of
`HARD_STEP_LIMIT = 1_000_000` instructions protects the browser from runaway
loops even when a caller asks for more.

Runtime faults are ordinary values, never panics:

| Fault | Cause |
| --- | --- |
| `InvalidInstructionPointer { ip }` | `IP` is not the start of any instruction |
| `InstructionPointerInData { ip }` | `IP` lands inside a `DB`/`DW` declaration |
| `UnsupportedInstruction { mnemonic, address }` | assembled, but not interpreted yet |
| `InvalidOperand { address, message }` | defensive check on a hand-built program |
| `InvalidRegisterWrite { register }` | attempted write to `CS` |
| `ExecutionFinished` | step after halt, fault or step limit |
| `StepLimitExceeded` | reserved hard limit reached |

A faulted session is sticky: it stays `Faulted` and returns the same fault until a
new session is created.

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

Unsupported real instructions (for example `XCHG`, `LEA`, `TEST`) report
`E3002`/`E3009`, while unknown mnemonics report `E3001`, so typos and missing
features stay distinguishable.

## Known limitations

- No machine-code/byte image yet. Sizes and typed operands are available.
- The interpreter runs the assembled IR, not encoded bytes, and executes only
  the subset listed under "Execution model". Other accepted instructions fault
  with `RuntimeFault::UnsupportedInstruction` at run time.
- `ORG`, `EQU`, `DUP`, `ALIGN`, `END`, `.MODEL`, `SEGMENT`, `ASSUME` and other
  directive/linker constructs are rejected explicitly (`E4005`). The flat layout
  is fixed at origin zero.
- Segment override prefixes (`ES:[BX]`) are rejected (`E3009`).
- Far calls/returns, `SHORT`/`NEAR`/`FAR` qualifiers, 186+ forms such as
  `PUSH immediate`, two-operand `IMUL`, and shift counts other than the literal
  `1` or `CL` are rejected.
- One statement per line; labels require a colon. Labels may share a line with
  their statement.
- Only ASCII source/string bytes are supported.
- `POP CS` is accepted because it exists on the 8086, although it is unusual and
  not portable to later CPUs.
- The assembler and interpreter are not exposed through the WASM boundary or
  wired into the UI yet; the existing ABI v1 connectivity check still works. The
  structured Rust result and the step API are the integration boundary for the
  next phase.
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
