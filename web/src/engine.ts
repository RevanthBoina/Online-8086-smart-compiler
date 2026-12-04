/**
 * Host side of the Rust engine's WebAssembly boundary (ABI v3).
 *
 * Every value shown in the UI comes from these calls. Nothing is computed or
 * remembered here beyond calling the module: the client only frames requests
 * and decodes the JSON payloads documented in `engine/src/wasm.rs`.
 */

export const ABI_VERSION = 3;

export type ExecutionStatus =
  | 'ready'
  | 'running'
  | 'paused'
  | 'halted'
  | 'terminated'
  | 'faulted'
  | 'step-limit-reached';

export type Registers = {
  ax: number; bx: number; cx: number; dx: number;
  si: number; di: number; bp: number; sp: number;
  cs: number; ds: number; es: number; ss: number;
  ah: number; al: number; bh: number; bl: number;
  ch: number; cl: number; dh: number; dl: number;
};

export type Flags = {
  cf: boolean; pf: boolean; af: boolean; zf: boolean; sf: boolean; of: boolean;
};

export type Diagnostic = {
  severity: 'error' | 'warning';
  code: string;
  message: string;
  line: number;
  column: number;
  length: number;
};

export type SymbolInfo = {
  name: string;
  address: number;
  kind: 'label' | 'data';
  size: number;
  line: number;
  column: number;
};

export type ProgramInfo = {
  origin: number;
  entry: number;
  instructionCount: number;
  codeSize: number;
  instructions: Array<{
    address: number;
    size: number;
    mnemonic: string;
    text: string;
    line: number;
    column: number;
    length: number;
  }>;
  data: Array<{ address: number; size: number; line: number }>;
};

export type AssemblyReport = {
  success: boolean;
  errorCount: number;
  program: ProgramInfo | null;
  diagnostics: Diagnostic[];
  symbols: SymbolInfo[];
};

export type RuntimeFault = {
  kind:
    | 'invalid-instruction-pointer'
    | 'instruction-pointer-in-data'
    | 'unsupported-instruction'
    | 'division-error'
    | 'unsupported-interrupt'
    | 'unsupported-dos-function'
    | 'unterminated-string'
    | 'invalid-operand'
    | 'invalid-register-write'
    | 'execution-finished'
    | 'step-limit-exceeded'
    | 'no-session'
    | 'invalid-call';
  message: string;
  address: number | null;
  line: { line: number; column: number; length: number } | null;
  mnemonic: string | null;
  register: string | null;
};

export type MemoryChange = { address: number; before: number; after: number };

export type StepRecord = {
  revision: number;
  address: number;
  ipBefore: number;
  ipAfter: number;
  mnemonic: string;
  text: string;
  size: number;
  line: number;
  column: number;
  registersBefore: Registers;
  registersAfter: Registers;
  flagsBefore: Flags;
  flagsAfter: Flags;
  registerChanges: Array<{ register: string; before: number; after: number }>;
  flagChanges: Array<{ flag: string; before: boolean; after: boolean }>;
  memoryChanges: MemoryChange[];
};

export type SessionState = {
  status: ExecutionStatus;
  revision: number;
  ip: number;
  stepCount: number;
  resumable: boolean;
  halted: boolean;
  terminated: boolean;
  exitCode: number | null;
  output: string;
  registers: Registers;
  flags: Flags;
  fault: RuntimeFault | null;
  historyLimit: number;
  droppedHistory: number;
  historyLength: number;
  lastStep: StepRecord | null;
};

export type MemoryWindow = {
  address: number;
  length: number;
  memorySize: number;
  bytes: number[];
};

type EngineExports = {
  memory: WebAssembly.Memory;
  engine_abi_version: () => number;
  engine_alloc: (length: number) => number;
  engine_dealloc: (pointer: number, length: number) => void;
  engine_reset_allocator: () => void;
  engine_live_allocations: () => number;
  engine_memory_size: () => number;
  engine_hard_step_limit: () => number;
  engine_assemble: (pointer: number, length: number) => number;
  engine_session_state: () => number;
  engine_step: () => number;
  engine_step_back: () => number;
  engine_apply_source: (pointer: number, length: number) => number;
  engine_run: (steps: number) => number;
  engine_continue: () => number;
  engine_reset: () => number;
  engine_clear_session: () => number;
  engine_history: () => number;
  engine_set_history_limit: (limit: number) => number;
  engine_read_memory: (address: number, length: number) => number;
  engine_last_error: () => number;
  engine_supported_mnemonics: () => number;
};

export type EngineFailure = 'missing' | 'abi' | 'corrupt' | 'runtime';

export class EngineError extends Error {
  readonly reason: EngineFailure;

  constructor(reason: EngineFailure, message: string) {
    super(message);
    this.name = 'EngineError';
    this.reason = reason;
  }
}

const HEADER_BYTES = 4;
const encoder = new TextEncoder();

/** A loaded Rust engine. Every method crosses the real WASM boundary. */
export class Engine {
  readonly abiVersion: number;
  readonly memorySize: number;
  readonly hardStepLimit: number;
  private readonly exports: EngineExports;

  private constructor(wasm: EngineExports, abiVersion: number) {
    this.exports = wasm;
    this.abiVersion = abiVersion;
    this.memorySize = wasm.engine_memory_size();
    this.hardStepLimit = wasm.engine_hard_step_limit();
  }

  /** Inspect exports, validate the ABI and wrap the instance. */
  static fromInstance(instance: WebAssembly.Instance): Engine {
    const wasm = instance.exports as unknown as EngineExports;
    if (typeof wasm.engine_abi_version !== 'function') {
      throw new EngineError('corrupt', 'The WebAssembly module does not export engine_abi_version.');
    }
    const abiVersion = wasm.engine_abi_version();
    if (abiVersion !== ABI_VERSION) {
      throw new EngineError(
        'abi',
        `Unsupported engine ABI v${abiVersion}; this build expects v${ABI_VERSION}. Refresh the page; if running locally, rebuild the WASM module.`,
      );
    }
    for (const name of [
      'engine_alloc', 'engine_dealloc', 'engine_assemble', 'engine_session_state',
      'engine_step', 'engine_step_back', 'engine_apply_source', 'engine_run', 'engine_continue', 'engine_reset',
      'engine_history', 'engine_read_memory', 'engine_set_history_limit', 'memory',
    ] as const) {
      if (!(name in wasm)) throw new EngineError('corrupt', `The WebAssembly module is missing ${name}.`);
    }
    return new Engine(wasm, abiVersion);
  }

  /** Read a length-prefixed JSON result and free it in the same call. */
  private take(pointer: number): unknown {
    if (!pointer) throw new EngineError('runtime', 'The engine returned a null result pointer.');
    const memory = new DataView(this.exports.memory.buffer);
    const length = memory.getUint32(pointer, true);
    const start = pointer + HEADER_BYTES;
    const bytes = new Uint8Array(this.exports.memory.buffer, start, length);
    let text: string;
    try {
      text = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
    } finally {
      this.exports.engine_dealloc(pointer, length + HEADER_BYTES);
    }
    try {
      return JSON.parse(text) as unknown;
    } catch {
      throw new EngineError('corrupt', `The engine returned malformed JSON: ${text.slice(0, 120)}`);
    }
  }

  /** Assemble source through the Rust assembler and start a fresh session. */
  assemble(source: string): AssemblyReport {
    // A blank line has the same assembly semantics as an empty source while
    // still providing an exact, nonzero registered allocation to the ABI.
    const bytes = encoder.encode(source || "\n");
    const pointer = this.exports.engine_alloc(bytes.length || 1);
    if (!pointer) throw new EngineError('runtime', 'The engine could not allocate source memory.');
    try {
      new Uint8Array(this.exports.memory.buffer, pointer, bytes.length).set(bytes);
      const report = this.take(this.exports.engine_assemble(pointer, bytes.length)) as AssemblyReport;
      if (report && typeof report.success === 'boolean') return report;
      throw new EngineError('corrupt', 'The assembler returned an unexpected payload.');
    } finally {
      this.exports.engine_dealloc(pointer, bytes.length || 1);
    }
  }

  applySource(source: string): { applied: boolean; report: AssemblyReport; compatibilityError: string | null } {
    const bytes = encoder.encode(source || '\n');
    const pointer = this.exports.engine_alloc(bytes.length);
    if (!pointer) throw new EngineError('runtime', 'The engine could not allocate source memory.');
    try {
      new Uint8Array(this.exports.memory.buffer, pointer, bytes.length).set(bytes);
      const payload = this.take(this.exports.engine_apply_source(pointer, bytes.length)) as Record<string, unknown>;
      if (payload && payload.kind === 'invalid-call') throw new EngineError('runtime', String(payload.message));
      if (!payload || typeof payload.applied !== 'boolean' || !payload.report || typeof payload.report !== 'object') {
        throw new EngineError('corrupt', 'The engine returned an unexpected checkpoint response.');
      }
      return payload as { applied: boolean; report: AssemblyReport; compatibilityError: string | null };
    } finally { this.exports.engine_dealloc(pointer, bytes.length); }
  }

  stepBack(): SessionState {
    return this.take(this.exports.engine_step_back()) as SessionState;
  }

  sessionState(): SessionState {
    return this.take(this.exports.engine_session_state()) as SessionState;
  }

  step(): SessionState {
    return this.take(this.exports.engine_step()) as SessionState;
  }

  run(steps: number): SessionState {
    return this.take(this.exports.engine_run(steps)) as SessionState;
  }

  continueRunning(): SessionState {
    return this.take(this.exports.engine_continue()) as SessionState;
  }

  reset(): SessionState {
    return this.take(this.exports.engine_reset()) as SessionState;
  }

  clearSession(): void {
    this.take(this.exports.engine_clear_session());
  }

  history(): { historyLimit: number; droppedHistory: number; history: StepRecord[] } | null {
    const payload = this.take(this.exports.engine_history()) as Record<string, unknown>;
    if (payload && typeof payload.kind === 'string') return null;
    return payload as { historyLimit: number; droppedHistory: number; history: StepRecord[] };
  }

  setHistoryLimit(limit: number): SessionState {
    return this.take(this.exports.engine_set_history_limit(limit)) as SessionState;
  }

  readMemory(address: number, length: number): MemoryWindow {
    return this.take(this.exports.engine_read_memory(address >>> 0, length >>> 0)) as MemoryWindow;
  }

  supportedMnemonics(): string[] {
    return this.take(this.exports.engine_supported_mnemonics()) as string[];
  }

  /** Live allocation count, for tests that check for leaks. */
  liveAllocations(): number {
    return this.exports.engine_live_allocations();
  }

  lastError(): unknown {
    return this.take(this.exports.engine_last_error());
  }

  dispose(): void {
    this.exports.engine_reset_allocator();
  }
}

/** Instantiate a module from bytes fetched by the caller. */
export async function engineFromBytes(bytes: BufferSource): Promise<Engine> {
  let instance: WebAssembly.Instance;
  try {
    ({ instance } = await WebAssembly.instantiate(bytes, {}));
  } catch (error) {
    throw new EngineError(
      'corrupt',
      `The WebAssembly module could not be instantiated: ${error instanceof Error ? error.message : String(error)}`,
    );
  }
  return Engine.fromInstance(instance);
}

// Vite fingerprints this generated binary in production. Tying its URL to its
// content prevents a new frontend from reusing an older cached public module.
export const ENGINE_WASM_URL = new URL('./generated/engine.wasm', import.meta.url).href;

/** Fetch and start the engine from the app's own static files. */
export async function loadEngine(url = ENGINE_WASM_URL): Promise<Engine> {
  let response: Response;
  try {
    response = await fetch(url);
  } catch {
    throw new EngineError('missing', `Could not reach the engine. Refresh the page; if running locally, run npm run build:wasm.`);
  }
  if (!response.ok) {
    throw new EngineError('missing', `Could not fetch the engine (HTTP ${response.status}). Refresh the page; if running locally, run npm run build:wasm.`);
  }
  const bytes = await response.arrayBuffer();
  if (bytes.byteLength === 0) {
    throw new EngineError('corrupt', 'engine.wasm is empty. Rebuild it with npm run build:wasm.');
  }
  return engineFromBytes(bytes);
}
