# Assembly Lab

A browser-only 8086 assembler and simulator, currently at the **foundation** stage. The editor provides basic lexical highlighting; assembly, diagnostics, execution and simulation are not implemented. The only Rust/WASM export is a versioned connectivity check.

## Setup and commands

Requirements: Node.js 20+ (22 recommended), npm, Rust stable with Cargo, and the `wasm32-unknown-unknown` target. No backend is required.

```sh
npm ci
rustup target add wasm32-unknown-unknown
npm run build:wasm       # generates web/public/engine.wasm from Rust
npm run dev              # open the Vite URL
cargo test               # Rust unit and integration tests
npm test                 # Vitest tests
npx playwright install --with-deps chromium
npm run test:e2e          # requires the generated WASM and Chromium
npm run build            # production frontend; build WASM first to include it
npm run preview
```

`npm run build` can build the frontend without WASM, but the app will report the missing module; it does not pretend the engine is connected. Rebuild WASM after changes to the Rust engine. The generated binary is intentionally ignored by Git. Vite copies it into the production build. Monaco is bundled locally; after the application assets have been served, no API or external CDN is needed for the engine or editor.

## Foundation limits

This phase deliberately implements no assembler or CPU. The editor highlights tokens but does not validate them. The only engine call reports ABI version 1; the UI reflects success or failure instead of displaying a simulated machine. The high-volume Monaco bundle currently produces a Vite chunk-size warning and can be split when the workspace panels are added.

## Current structure

```text
Cargo.toml                    Rust workspace
engine/
  Cargo.toml                  Engine crate (native tests and WASM cdylib)
  src/lib.rs                  Versioned, dependency-free WASM export
  tests/abi.rs                Rust integration test
scripts/build-wasm.mjs        Builds and copies the Rust WASM artifact
web/
  public/                     Generated WASM goes here
  src/
    App.tsx                   Foundation UI and Monaco highlighting
    engine.ts                 Fetch, instantiate, and validate WASM ABI
    monaco.ts                 Local Monaco and worker configuration
    main.tsx, style.css       React entry and Tailwind styling
    *.test.ts(x)              Frontend unit tests
  tests/                      Test setup and Playwright browser smoke test
index.html                    Vite entry
vite.config.ts                Vite, Tailwind, Vitest configuration
playwright.config.ts          Browser test configuration
```

## Proposed architecture for later phases

These modules are intentionally **proposed**, not implemented placeholders:

```text
engine/src/
  lexer.rs, parser.rs         Tokens, source spans, syntax tree and diagnostics
  assembler.rs, symbols.rs    Directives, layout, label/variable resolution
  instruction.rs              Typed instructions and operands
  cpu.rs, registers.rs        CPU state, register aliases and execution status
  memory.rs, addressing.rs    Byte-addressed memory and effective addresses
  execute.rs, flags.rs         Instruction semantics and flag arithmetic
  stack.rs, interrupts.rs     Stack mechanics and DOS I/O boundary
  history.rs                  Snapshots/deltas and reversible navigation
  wasm.rs                     Stable browser-facing engine API
web/src/
  components/                 Editor, registers, flags, memory, timeline, console
  hooks/                      Execution and engine lifecycle orchestration
  engine/                     Typed WASM adapter and error conversion
```

The parser produces source-spanned syntax and diagnostics; the assembler resolves symbols into typed instructions. The execution layer operates on CPU and memory state through explicit addressing, flag, stack and interrupt helpers. An execution history records state changes for backward and forward navigation; I/O must be captured alongside state to remain deterministic. A versioned WASM boundary exposes structured results to React without a server. The frontend controls scheduling for run/pause and renders errors, memory, registers and history. Precise instruction coverage and semantics will be established and tested during implementation.

The current ABI uses a raw numeric WASM export rather than generated bindings, because the foundation only needs a connectivity check. A richer, versioned interface can be added when structured state and I/O are implemented.
