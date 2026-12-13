# 8086 Smart Compiler

A browser-only 8086 assembler, machine-code encoder and stepping simulator. The
lexer, parser, symbol table, two-pass assembler, encoder, decoder and
interpreter are written in Rust and compiled to WebAssembly; the workspace is
React + TypeScript + Monaco. There is no backend and no JavaScript
re-implementation of the machine: every register, flag, memory byte, machine
code byte and diagnostic on screen comes from the Rust engine.

- Compiler: <https://revanthboina.github.io/Online-8086-smart-compiler/compile/>
- Source: <https://github.com/RevanthBoina/Online-8086-Smart-compiler>

## Status

| Area | Status |
| --- | --- |
| Tokens, source spans and lexical diagnostics | Implemented |
| Labels, DB/DW, operands, addressing and operand-size validation | Implemented |
| Two-pass layout, forward references, symbol table | Implemented |
| Typed assembled instructions and resolved operands | Implemented |
| Flat 8086 machine-code encoding and `.bin` download | Implemented |
| Decoder for every instruction the assembler emits | Implemented |
| Register file, flags and 1 MiB segmented memory | Implemented |
| Instruction fetch through a six-byte prefetch queue | Implemented |
| Stepwise interpreter (arithmetic, logic, MOV, jumps, loops) | Implemented subset |
| Stack, near calls, shifts/rotates, MUL/DIV, limited DOS interrupts | Implemented |
| Bounded execution history and step deltas | Implemented |
| Monaco editor, diagnostics, registers, flags, memory, history UI | Implemented |
| Browser ↔ Rust boundary | ABI v4 JSON interface over WASM |
| GitHub Pages deployment of `/compile` | Implemented (`.github/workflows/deploy.yml`) |

## Commands

Requirements: Node.js 20+ (22 recommended), npm, Rust 1.88 (pinned by
`rust-toolchain.toml`) and the `wasm32-unknown-unknown` target. There is no
backend.

```sh
npm ci
rustup target add wasm32-unknown-unknown
npm run build:wasm       # writes web/src/generated/engine.wasm
npm run dev              # Vite development server
npm test                 # Vitest suites (they load the real engine.wasm)
npm run lint             # ESLint + Prettier check
npm run build            # TypeScript + Vite + GitHub Pages post-build
npm run preview          # serve dist/ at http://localhost:4173
npx playwright install --with-deps chromium
npm run test:e2e         # Playwright, against the production build
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test               # Rust unit and integration tests
```

`npm run build` requires `engine.wasm` for a deployable artifact; `npm test`
also requires the generated module. Build WASM first.
`web/src/generated/engine.wasm` is generated and ignored by Git. It is the only
copy on disk: Vite imports it as a fingerprinted asset, and
`scripts/postbuild.mjs` copies the same bytes to `dist/engine.wasm` for the
unversioned URL.

### The browser workspace

The production bundle has three real HTML entry points, so GitHub Pages — a
static host without SPA fallback — can serve every route as a file:

| URL | File | Purpose |
| --- | --- | --- |
| `/Online-8086-smart-compiler/` | `dist/index.html` | redirects to `compile/` |
| `/Online-8086-smart-compiler/compile` and `…/compile/` | `dist/compile/index.html` | the compiler |
| `/Online-8086-smart-compiler/dev.html` | `dist/dev.html` | headless engine harness used by Playwright |
| anything else | `dist/404.html` | re-serves the compiler |

`npm run dev` serves the app at `/compile` as well, but the tests deliberately
run against the built output so the base path is verified the way Pages serves
it. `scripts/postbuild.mjs` moves `compile.html` to `compile/index.html`,
writes `404.html`, checks every referenced asset exists under the base path and
asserts no localhost URLs leaked into the HTML.

## Repository layout

```text
engine/
  src/
    lib.rs            Public engine API, ABI version, module wiring
    lexer.rs          ASCII tokenizer with byte offsets, lines and columns
    parser.rs         Statements, labels, data, operands and addressing
    instruction.rs    Registers, mnemonics, typed IR, assembled output types
    symbols.rs        Case-insensitive symbol table
    assembler.rs      Layout, validation, resolution and source map
    encoder.rs        Flat 8086 machine-code encoding
    decoder.rs        Machine code back to mnemonics and resolved operands
    prefetch.rs       Six-byte BIU queue: fetch, consume, flush
    diagnostics.rs    Stable error codes, severity and source spans
    registers.rs      Register file with byte-half read/write semantics
    flags.rs          Status flags and width-aware flag computation
    memory.rs         1 MiB memory, address translation and change log
    cpu.rs            CPU state, instruction boundary check, fetch/decode loop
    execute.rs        Per-mnemonic execution semantics
    execution.rs      Execution sessions, bounded runs, history, deltas
    faults.rs         Runtime faults with source locations
    serialize.rs      JSON contract for the browser boundary
    wasm.rs           Inspectable WASM ABI v4 exports and allocation rules
  tests/
    support/mod.rs    Shared fixtures: canonical program, golden bytes, sessions
    abi.rs            ABI v4 tests driving the exported boundary byte-for-byte
    assembler.rs      Assembler and parser integration tests
    encoder.rs        Golden byte image and addressing encodings
    decoder.rs        Decoder tests, including an encode→decode round trip
    prefetch.rs       Prefetch queue semantics
    image_load.rs     Program image loading into memory
    execution.rs      CPU, session, fault and checkpoint integration tests
    interpreter.rs    Shifts, arithmetic, stack, DOS interrupts and rewind
web/
  src/                React workspace: editor, registers, flags, memory, history
  tests/              Vitest (real engine.wasm) and Playwright specs
scripts/build-wasm.mjs   cargo build + copy engine.wasm into the static files
scripts/postbuild.mjs    GitHub Pages layout, 404 fallback and asset checks
.github/workflows/verify.yml     The one definition of "verified": fmt, clippy,
                                 Rust tests, WASM build, lint, tests, build, e2e
.github/workflows/ci.yml         Runs verify.yml on every push and pull request
.github/workflows/deploy.yml     Runs verify.yml, then builds and deploys to Pages
```

## Pipeline

1. **Lexer** — converts source into tokens with spans. Newlines are significant;
   comments run to the end of the line.
2. **Parser** — builds statement items: labels, instructions and `DB`/`DW`
   declarations. Operand expressions remain unresolved at this stage. Syntax
   errors are recovered at line boundaries; a label missing its colon is
   reported once and still defined.
3. **Layout (pass 1)** — walks statements in source order, assigns offsets,
   validates instruction forms and operand widths, and records every label. The
   validated form is kept on the layout so pass 2 does not validate again.
   Forward references are possible because labels get addresses before values are
   needed.
4. **Resolution (pass 2)** — evaluates symbols and expressions, checks immediate
   and jump ranges, and produces typed instructions, data entries and a source
   map.
5. **Encoding** — `encoder::encode` turns the assembled program into one flat
   image: instruction bytes and declared data at their offsets, zero elsewhere.
   The Machine panel and the `.bin` download render exactly these bytes.
6. **Result** — `AssemblyResult` exposes diagnostics and symbols even on failure;
   `program` is `Some` only when there are no errors.
7. **Execution** — `ExecutionSession` wraps a `Cpu`. The CPU writes the encoded
   image into memory, then fetches, decodes and executes one instruction at a
   time, recording before/after state.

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
- **The whole program image — code and declared data — is written into memory**
  at its assembled offsets, and every other byte is zero. The Memory panel, the
  prefetch queue and the decoder therefore read the same bytes: `MOV AX, 1234h`
  is `B8 34 12` in memory and in the step record. A `?` reservation reads back
  as zero rather than as an error.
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

`Mnemonic::ALL_MNEMONICS` is the single list of supported instructions; the
encoding, decoding, `engine_supported_mnemonics` and editor completion tables are
cross-checked against it by tests.

Supported forms:

- Register/immediate and register/memory transfers and arithmetic.
- Byte and word memory operands with `BYTE PTR` / `WORD PTR` where the width is
  otherwise ambiguous.
- Segment-register `MOV` (except loading `CS`), `PUSH`, and `POP`. There is no
  `MOV Sreg, Sreg` encoding on the 8086, so `MOV DS, CS` is rejected with a
  message that names the two working sequences (`MOV AX, CS` / `MOV DS, AX`, or
  `PUSH CS` / `POP DS`).
- One-operand `MUL`, `IMUL`, `DIV`, `IDIV`, `NEG`, `NOT`.
- Shifts/rotates with a count of `1` or `CL` only, as on the 8086. Any other
  literal, and any symbolic count, is rejected with `E3009`
  (`UNSUPPORTED_FORM`); `CL` is the only count register.
- Near `JMP`/`CALL` to labels, 16-bit registers and word memory; conditional
  jumps, `JCXZ` and the `LOOP` family use an 8-bit displacement.
- `RET` with no operand or a 16-bit byte count.
- `INT` with a constant 8-bit vector.

### Directives and data

Labels need a colon. The example below is the one the compiler's starter
programs and tests use:

```asm
count:  DB 10
values: DW 1000, -2, ?
msg:    DB 'Hi', 13, 10, 0
msgptr: DW OFFSET msg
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
- A displacement is a 16-bit field, so `[0FFFFh]` and `[BX+0FFFFh]` are both
  accepted, and `[BX-1]` means `[BX+0FFFFh]`. Because a displacement is sized
  before its value is known, `[BX+0FFFFh]` uses `disp16` (`8B 87 FF FF`) while
  a value that fits in a signed byte uses `disp8` (`[BX+127]` → `8B 7F 7F`).
- Brackets stay balanced across a line break when a `+`/`-` continues the
  operand: `[BX +` on one line and `SI]` on the next is one operand.

Invalid address registers (`AX`, `CX`, `DX`, `SP`, segments, 8-bit registers),
invalid combinations, multiple base/index registers, and more than one symbol are
rejected.

## Instruction size model

Every instruction has a deterministic size used for addresses, jump validation,
`IP` advancement **and** encoding; the encoder rejects any instruction whose
bytes do not match the layout:

- Register/ModR/M forms follow 8086 encodings. Direct memory uses `disp16`;
  based/indexed memory uses no displacement for zero except `[BP]` (which uses
  `disp8=0`), `disp8` when a constant fits, otherwise `disp16`.
- Symbolic displacements always reserve `disp16`, so forward references never
  change instruction size.
- `MOV r16, imm16` is 3 bytes; `MOV r8, imm8` is 2; memory-immediate forms add the
  immediate width.
- Arithmetic/logic immediates are as wide as the operation: a byte operation
  uses `imm8`, a word operation uses `imm16`. The 8086's sign-extended `83 /r ib`
  short form is **not** modelled, so `SUB AX, 1` is 4 bytes (`2 + 2`) while
  `SUB AL, 1` is 3 bytes. This keeps every word-immediate size independent of the
  value, which also means a forward-referenced constant can never change the
  layout.
- `INC`/`DEC` 16-bit registers are 1 byte; other register/memory forms are 2 + EA.
- Direct near `JMP`/`CALL` are 3 bytes; indirect forms are 2 + EA; conditional
  jumps and `LOOP` are 2 bytes.
- Accumulator-specific short encodings (for example `A0`–`A3` for direct memory
  moves and `04`/`05` arithmetic immediates) are **not** used.

The 64 KiB limit is enforced with `E3011`.

### Absolute jump targets

A jump or call target is an absolute 16-bit offset. `JMP 0FFFFh` and
`JMP label` are valid; `JMP 70000` is out of range, and a negative literal such
as `JMP -1`, `CALL -5` or `JE -1` is rejected with `E3007` (`IMMEDIATE_RANGE`)
instead of silently assembling to the wrapped address `FFFFh`. Conditional jumps
and `LOOP` additionally check that the 8-bit displacement fits (`E4004`).

## Execution model

The CPU writes the encoded image into memory and then executes the machine code it
reads back:

1. `IP` must be the first byte of a known instruction. Landing inside an
   instruction faults with `misaligned-instruction-pointer`; landing in a data
   declaration faults with `instruction-pointer-in-data`.
2. The BIU queue is filled from memory two bytes at a time.
3. The instruction is decoded from the queued bytes and exactly those bytes are
   consumed, so the queue models real 8086 prefetching.
4. The decoded instruction is executed. If the bytes no longer match the
   assembled instruction at that address, the step record is marked `prefetched`.

Because the queue is already full before an instruction executes, a write by that
instruction cannot change bytes the BIU has already fetched. Self-modifying code
therefore takes effect on a later fetch, exactly as on hardware — and that limit
is stated in the UI (the session exposes `fetchModel`) rather than papered over.

A session starts from the program entry point with:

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

- `SHL`/`SAL`, `SHR`, `SAR`, `ROL`, `ROR`, `RCL`, `RCR` use the full 8086 count from `CL` or the literal `1`; a zero count preserves state.
- One-operand `MUL`, `IMUL`, `DIV`, `IDIV` use the implicit 8086 registers. Division faults on zero or quotient overflow without modifying registers.
- `PUSH`, `POP`, near `CALL`, and `RET` use `SS:SP`. `PUSH SP` stores the decremented 8086 value; `POP CS` faults explicitly.
- `INT 21h` supports functions `02h`, `09h`, and `4Ch`. Output and DOS exit code are retained in the session; unsupported vectors/functions and unterminated strings fault. This is not full DOS emulation.

Undefined flags are preserved by shifts/rotates, multiplication and division; defined flags are updated as required. DOS strings are scanned for at most 64 KiB.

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
assert_eq!(record.bytes, vec![0xB8, 0x03, 0x00]); // bytes actually fetched

let status = session.run(1_000_000);           // until HLT, fault or budget
assert_eq!(status, ExecutionStatus::Halted);
```

`StepRecord` holds the instruction, the bytes fetched for it, its address,
`ip_before`/`ip_after`, the full `Registers` and `Flags` before and after, and the
physical `MemoryChange` list (address, before, after) that the instruction
actually wrote. `ExecutionSession` keeps these records in `history()`, exposes
`registers()`, `flags()`, `memory()`, `ip()`, `step_count()`, `history_len()`,
`history_limit()` and `status()`, and stores the first `RuntimeFault` in
`fault()`. A typical browser driver is `step()` for single steps, `run(40)` for
the Run button and repeated `run` calls for Continue.

### Editing a running program

`apply_program` attaches reassembled source to the live checkpoint only when the
origin, entry point, instruction boundaries, data declarations and symbols are
unchanged. Two details matter:

- The current `IP` must be an instruction boundary **or** the byte just past the
  last instruction. The second case is a normal `HLT`: it advances `IP` and then
  halts, so without it the UI could never apply an edit after a finished run.
- Only the new *code* bytes are patched into memory. Declared data keeps the
  values the running program produced.

The UI therefore labels the action **Apply Changes & Continue** while the program
is paused or faulted, and **Apply Changes & Reset** once it has halted,
terminated or hit the step limit; in that last case the edited code is loaded and
the session restarts from its entry point instead of pretending it can continue.

### Bounded runs versus the hard limit

Two limits are deliberately distinct:

| Situation | Status | Resumable |
| --- | --- | --- |
| Nothing executed yet | `Ready` | yes |
| Progress made, more to do | `Running` | yes |
| `run(max_steps)` spent its budget | `Paused` | **yes** |
| `HLT` executed | `Halted` | no |
| DOS function 4Ch executed | `Terminated` | no |
| Runtime fault | `Faulted` | no |
| 1,000,000 instructions executed | `StepLimitReached` | no |

`ExecutionStatus::is_resumable()` and `is_terminal()` encode that distinction, so
`Step` and `Continue` work after a bounded `Run`, and the browser can enable
buttons from the engine's own state. `run(max_steps)` stops early on `HLT` or a
fault, and `run(0)` pauses without executing.

`reset()` builds a brand-new session from the same program (registers, flags,
memory, IP, step counter, history and faults all clear), and a faulted session
stays sticky — it keeps returning the same fault until it is reset. HLT is
terminal: further `step()`/`run()` calls report `ExecutionFinished`/`Halted`
without changing `step_count`.

History is bounded. A session keeps `DEFAULT_HISTORY_LIMIT = 256` records by
default, `ExecutionSession::with_history_limit` / `set_history_limit` change it,
and `dropped_history()` counts the records that rolled out. Each `StepRecord`
also exposes `register_changes()` and `flag_changes()`, which is what the history
panel renders.

Runtime faults are ordinary values, never panics:

| Fault `kind` | Cause |
| --- | --- |
| `invalid-instruction-pointer` | `IP` is not the start of any instruction |
| `instruction-pointer-in-data` | `IP` lands inside a `DB`/`DW` declaration |
| `misaligned-instruction-pointer` | `IP` lands inside an instruction, e.g. `JMP 1` into `B8 34 12` |
| `invalid-instruction` | the fetched bytes are not a valid encoding |
| `truncated-instruction` | the instruction runs past the end of code |
| `unsupported-instruction` | assembled, but not interpreted (e.g. `POP CS`) |
| `division-error` | zero divisor or quotient overflow |
| `unsupported-interrupt`, `unsupported-dos-function`, `unterminated-string` | `INT` handling |
| `invalid-operand` | defensive check on a hand-built program |
| `invalid-register-write` | attempted write to `CS` |
| `execution-finished` | step after halt, fault or step limit |
| `step-limit-exceeded` | reserved hard limit reached |

A faulted session is sticky: it stays `Faulted` and returns the same fault until a
new session is created. A fault is *not* the end of the checkpoint, so editing the
faulting line and applying it resumes in place.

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
    pub instructions: Vec<AssembledInstruction>, // address, size, mnemonic, operands, bytes, span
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
- `E2xxx`: syntax errors (operands, brackets, labels, empty declarations).
- `E3xxx`: instruction/operand/address/size/range errors.
- `E4xxx`: symbols, jumps, directives and data values.

Real 8086 instructions that are not implemented (`XCHG`, `LEA`, `TEST`, …)
report `E3002` (`UNSUPPORTED_INSTRUCTION`), while unknown mnemonics report
`E3001`. Instructions introduced after the 8086 (`PUSHA`, `ENTER`, `BOUND`,
`ARPL`, …) are reported as unknown for this CPU, not as "not supported yet".

## Known limitations

- The interpreter executes only the subset listed under "Execution model".
  Other accepted instructions fault with `RuntimeFault::UnsupportedInstruction`
  at run time.
- `ORG`, `EQU`, `DUP`, `ALIGN`, `END`, `.MODEL`, `SEGMENT`, `ASSUME` and other
  directive/linker constructs are rejected explicitly (`E4005`). The flat layout
  is fixed at origin zero.
- Segment override prefixes (`ES:[BX]`) are rejected (`E3009`); the parser
  reports the override once and keeps checking the rest of the statement.
- Far calls/returns, `SHORT`/`NEAR`/`FAR` qualifiers, 186+ forms such as
  `PUSH immediate`, two-operand `IMUL`, and shift counts other than the literal
  `1` or `CL` are rejected.
- One statement per line; labels require a colon. Labels may share a line with
  their statement.
- Only ASCII source/string bytes are supported.
- `POP CS` assembles but faults at runtime; a jump is the only way this model
  changes `CS`.
- DOS compatibility is limited to `INT 21h` functions 02h, 09h and 4Ch.
- Execution history is a bounded window of recent steps, not an unbounded
  timeline; a UI can show at most `history_limit` records at a time.
- Writes to the bytes of the instruction in flight take effect on a later fetch,
  because the bytes were already prefetched. This is the hardware behaviour and
  the session reports it as `fetchModel`; a write to a *later* instruction is
  seen the next time that instruction is fetched.
- Tailwind is imported for its CSS reset only. The workspace is styled by
  `web/src/style.css`; there are no Tailwind utility classes in the components.

## WebAssembly boundary (ABI v4)

ABI v1 was a single `engine_abi_version()` probe. ABI v2 added the
assemble/execute/step interface, ABI v3 added checkpoints
(`engine_apply_source`) and kept a session when assembly failed, and ABI v4 added
machine-code reporting (`engine_encode`, per-step `bytes`) plus the typed
prefetch/decode faults above. `engine_abi_version()` returns `4`. The Rust side
lives in `engine/src/wasm.rs` and is described by `engine/src/serialize.rs`; the
host side is `web/src/engine.ts`.

### Ownership rules

The host owns every allocation:

1. `engine_alloc(len)` reserves `len` writable bytes and returns a pointer.
2. The host writes UTF-8 source into `memory[ptr .. ptr+len]`.
3. A command returns a pointer to a length-prefixed result: a little-endian
   `u32` byte length, then that many UTF-8 bytes.
4. The host reads the payload and calls `engine_dealloc(ptr, len + 4)`.

Each command replaces the previous result buffer, so at most one result can be
alive at a time. `engine_reset_allocator()` frees everything and drops the
session (used when the page unloads), and `engine_live_allocations()` exposes the
live count for leak tests.

### Exports

| Export | Purpose |
| --- | --- |
| `engine_abi_version` | returns `4` |
| `engine_alloc` / `engine_dealloc` / `engine_reset_allocator` / `engine_live_allocations` | explicit memory ownership |
| `engine_memory_size` / `engine_hard_step_limit` | 1 MiB / 1,000,000 |
| `engine_assemble(ptr, len)` | Rust assembler report: diagnostics, program, symbols |
| `engine_encode(ptr, len)` | flat machine-code image and per-instruction bytes |
| `engine_session_state` | status, IP, registers, flags, fault, history length, `fetchModel` |
| `engine_step` / `engine_step_back` / `engine_run(steps)` / `engine_continue` | real interpreter calls and bounded rewind |
| `engine_apply_source(ptr, len)` | reassemble and attach only if checkpoint-compatible |
| `engine_reset` / `engine_clear_session` | fresh session / drop the session |
| `engine_history` / `engine_set_history_limit(n)` | bounded step records |
| `engine_read_memory(address, len)` | bounded memory window (max 4096 bytes) |
| `engine_supported_mnemonics` | what the interpreter executes today |
| `engine_last_error` | last malformed-call error |

Statuses are `ready`, `running`, `paused`, `halted`, `terminated`, `faulted` and
`step-limit-reached`; the browser distinguishes a missing module, a bad ABI, a
corrupt payload, an assembly failure, a runtime fault, an unsupported
instruction and a normal halt. No Rust struct crosses the boundary — only the
documented JSON fields, and `web/src/engine.ts` validates them field by field.

## User interface

`/compile` is a compiler workspace rather than a landing page:

- **Header** — product name and the live engine status: **Ready · WASM** once the
  Rust module is loaded (there is no file name in the header — the editor panel
  names the active example).
- **Editor** — Monaco with an `asm8086` language: Monarch tokens, bracket
  config, hover documentation for every mnemonic and flag, and completion. Six
  starter programs, Clear and Reset editor actions.
- **Controls** — Assemble, Run/Pause/Continue, Step, Step Back, Reset, and the
  checkpoint action described above, with adjustable instruction rate.
  Continuous execution uses bounded Rust batches and yields to the browser
  between batches.
- **Checkpoint editing** — source edits pause execution; Apply Changes & Continue
  or Reset preserves CPU and RAM only if the origin, entry, instruction
  boundaries, data values and symbol layout remain compatible. Older history
  stays available but its source links are disabled after revision changes.
- **Inspector** — open and close a single selected CPU, Flags, Memory, History,
  Machine, Output or Diagnostics view. Error indicators remain visible outside
  the Inspector.
- **Themes** — dark blue/black by default, or a locally persisted light blue/white
  theme.
- **Diagnostics** — build and source-located runtime diagnostics with click-to-jump
  and Monaco markers. DOS output is displayed in the Output view.
- **Registers** — AX/BX/CX/DX with AH/AL… byte halves, SI/DI/BP/SP, the four
  segment registers and IP, in hex with decimal underneath. Changed values (and
  the byte halves of changed words) are highlighted from the engine's own
  `registerChanges` list.
- **Flags** — CF, PF, AF, ZF, SF, OF as 1/0 indicators, never hardcoded.
- **Memory** — a 128-byte window of the 1 MiB physical space with hex, ASCII,
  address navigation, previous/next ranges, and highlighting for the bytes the
  last instruction wrote. Program code is visible exactly as encoded.
- **Machine** — the flat encoded image, per-instruction opcode/ModR/M/fields, and
  a `.bin` download of the same bytes.
- **History** — address, instruction, the fetched bytes, `IP before → after`,
  changed registers, flags and memory, retained to a configurable limit (16–256)
  and rendered from the bounded engine buffer. A step whose bytes differ from the
  assembled instruction is marked as prefetched. Clicking an entry jumps to its
  line.

## CI and deployment

`.github/workflows/verify.yml` is the single definition of a verified change. It
runs on every call with:

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `npm run build:wasm`, then the same module is handed to the web job
- `npm ci`, `npm run lint` (ESLint + Prettier), `npm test`, `npm run build`
- Playwright against the built output (`npx playwright test`)
- a failure reporter that turns the Playwright JSON report into check annotations

`.github/workflows/ci.yml` calls it on **every push to `main` and every pull
request**, so a direct push can no longer skip verification.

`.github/workflows/deploy.yml` calls the same workflow before building, then:

- builds with `VITE_BASE=/Online-8086-smart-compiler/` and checks
  `dist/compile/index.html`, `dist/404.html`, `dist/engine.wasm`,
  `dist/engine-asset.txt` and `dist/.nojekyll` exist with assets under the base
  path,
- deploys `dist/` with `actions/configure-pages`,
  `actions/upload-pages-artifact` and `actions/deploy-pages` using `pages: write`
  and `id-token: write`,
- `Verify the deployed compiler` fetches the published URLs over HTTP, checks the
  fingerprinted `engine.wasm` path and its magic bytes,
- `Drive the deployed compiler in Chromium` runs `web/tests/live.spec.ts` with
  `LIVE_BASE_URL` set to the deployed URL. That spec loads the real page, asserts
  the header reports **Ready**, clicks **Assemble** and **Run**, reads AX=000F,
  BX=000A, CX=000F and PF=1 out of the register and flag panels, reloads to prove
  refresh safety, checks the root redirect, the harness page and the engine
  module, and fails on any failed JS/CSS/WASM request or console error.

The deployed compiler is
<https://revanthboina.github.io/Online-8086-smart-compiler/compile/>.

## Licence and citation

Apache-2.0; see [`LICENSE`](LICENSE). Citation metadata is in
[`CITATION.cff`](CITATION.cff).
