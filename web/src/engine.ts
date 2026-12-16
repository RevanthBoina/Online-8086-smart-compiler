/**
 * Host side of the Rust engine's WebAssembly boundary (ABI v4).
 *
 * Every value shown in the UI comes from these calls. Nothing is computed or
 * remembered here beyond calling the module: the client only frames requests
 * and decodes the JSON payloads documented in `engine/src/wasm.rs`.
 */

export const ABI_VERSION = 4;

export type ExecutionStatus =
  | 'ready'
  | 'running'
  | 'paused'
  | 'waiting-for-input'
  | 'halted'
  | 'terminated'
  | 'faulted'
  | 'step-limit-reached';

export type QueueEntry = {
  cs: number;
  ip: number;
  physicalAddress: number;
  byte: number;
};

export type FetchEvent = {
  cs: number;
  offset: number;
  bytes: number[];
};

export type FlushEvent = {
  cs: number;
  target: number;
  discarded: number;
};

export type PipelineEvent =
  | { type: 'fetch'; cs: number; offset: number; bytes: number[] }
  | { type: 'consume'; cs: number; ip: number; physicalAddress: number; byte: number }
  | { type: 'flush'; cs: number; target: number; discarded: number };

export type PrefetchQueueState = {
  capacity: number;
  length: number;
  fetchSegment: number;
  nextFetchOffset: number;
  fetchCount: number;
  fetchedBytes: number;
  consumedBytes: number;
  flushCount: number;
  emptyWaitCount: number;
  entries: QueueEntry[];
  lastFetch: FetchEvent | null;
  lastFlush: FlushEvent | null;
  lastConsumed: QueueEntry | null;
  events: PipelineEvent[];
};

export type PipelineState = {
  stage: string;
  instructionAddress: number | null;
  instruction: string | null;
  bytes: number[];
  queue: PrefetchQueueState;
};

export type PendingInputKind = 'char-echo' | 'char-no-echo' | 'buffered-line';

export type PendingInput = {
  kind: PendingInputKind;
  echo: boolean;
  maxLength: number;
  bufferSegment: number | null;
  bufferOffset: number | null;
  instructionAddress: number;
  initialBytes: number[];
};

export type Registers = {
  ax: number; bx: number; cx: number; dx: number;
  si: number; di: number; bp: number; sp: number;
  cs: number; ds: number; es: number; ss: number;
  ah: number; al: number; bh: number; bl: number;
  ch: number; cl: number; dh: number; dl: number;
};

export type Flags = {
  cf: boolean; pf: boolean; af: boolean; zf: boolean; sf: boolean; of: boolean;
  if: boolean; df: boolean; tf: boolean;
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

export type MachineField = { kind: 'immediate' | 'displacement' | 'relative' | 'address'; offset: number; width: 8 | 16; value: number };
export type MachineInstruction = { address: number; mnemonic: string; line: number; column: number; length: number; bytes: Uint8Array; opcode: number; modrmOffset: number | null; fields: MachineField[] };
export type SourceValue = { line: number; column: number; length: number; value: number; width: 8 | 16; address: boolean };
export type MachineImage = { sourceValues: SourceValue[]; origin: number; entry: number; codeSize: number; dataSize: number; bytes: Uint8Array; instructions: MachineInstruction[] };

function decodeHex(value: unknown): Uint8Array {
  if (typeof value !== 'string' || !/^(?:[0-9a-fA-F]{2})*$/.test(value) || value.length > 131072) throw new EngineError('corrupt', 'Invalid machine-code bytes.');
  return Uint8Array.from(value.match(/../g) ?? [], pair => Number.parseInt(pair, 16));
}

function decodeImage(payload: unknown): MachineImage {
  if (!payload || typeof payload !== 'object') throw new EngineError('corrupt', 'Invalid encoding response.');
  const result = payload as Record<string, unknown>;
  if (result.success === false) {
    const report = result.report as AssemblyReport | undefined;
    throw new EngineError('runtime', typeof result.message === 'string' ? result.message : report?.diagnostics?.[0]?.message ?? 'Assembly failed.');
  }
  const number = (value: unknown, max: number): value is number => Number.isInteger(value) && (value as number) >= 0 && (value as number) <= max;
  if (result.success !== true || !number(result.origin, 65535) || !number(result.entry, 65535) || !number(result.codeSize, 65536) || !number(result.dataSize, 65536) || !Array.isArray(result.instructions)) throw new EngineError('corrupt', 'Invalid encoding metadata.');
  const image = decodeHex(result.hex);
  if (image.length + result.origin > 65536) throw new EngineError('corrupt', 'Machine image exceeds the segment.');
  const instructions = result.instructions.map((item: unknown): MachineInstruction => {
    if (!item || typeof item !== 'object') throw new EngineError('corrupt', 'Invalid instruction metadata.');
    const i = item as Record<string, unknown>;
    const bytes = decodeHex(i.hex);
    if (!number(i.address, 65535) || !number(i.line, 0xffffffff) || !number(i.column, 0xffffffff) || !number(i.length, 0xffffffff) || typeof i.mnemonic !== 'string' || !number(i.opcode, 255) || bytes[0] !== i.opcode || !(i.modrmOffset === null || (number(i.modrmOffset, bytes.length - 1))) || !Array.isArray(i.fields) || i.address < (result.origin as number) || i.address + bytes.length > (result.origin as number) + image.length || bytes.some((b, n) => image[(i.address as number) - (result.origin as number) + n] !== b)) throw new EngineError('corrupt', 'Invalid instruction metadata.');
    const fields = i.fields.map((value: unknown): MachineField => {
      if (!value || typeof value !== 'object') throw new EngineError('corrupt', 'Invalid encoding field.');
      const f = value as Record<string, unknown>;
      if (!['immediate', 'displacement', 'relative', 'address'].includes(String(f.kind)) || (f.width !== 8 && f.width !== 16) || !number(f.offset, bytes.length - f.width / 8) || !Number.isSafeInteger(f.value)) throw new EngineError('corrupt', 'Invalid encoding field.');
      return f as MachineField;
    });
    return { address: i.address, line: i.line, column: i.column, length: i.length, mnemonic: i.mnemonic, bytes, opcode: i.opcode, modrmOffset: i.modrmOffset as number | null, fields };
  });
  if (!Array.isArray(result.sourceValues)) throw new EngineError('corrupt', 'Invalid source values.');
  const sourceValues = result.sourceValues.map((value: unknown): SourceValue => {
    if (!value || typeof value !== 'object') throw new EngineError('corrupt', 'Invalid source value.');
    const v = value as Record<string, unknown>;
    if (!number(v.line, 0xffffffff) || !number(v.column, 0xffffffff) || !number(v.length, 0xffffffff) || !Number.isSafeInteger(v.value) || (v.width !== 8 && v.width !== 16) || typeof v.address !== 'boolean') throw new EngineError('corrupt', 'Invalid source value.');
    return v as SourceValue;
  });
  return { origin: result.origin, entry: result.entry, codeSize: result.codeSize, dataSize: result.dataSize, bytes: image, instructions, sourceValues };
}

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
  pipeline: PipelineState | null;
  pendingInput: PendingInput | null;
};

function isFiniteNonNegative(value: unknown): value is number {
  return typeof value === 'number' && Number.isInteger(value) && value >= 0;
}

function parseQueueEntry(value: unknown): QueueEntry {
  if (!value || typeof value !== 'object') throw new EngineError('corrupt', 'Invalid queue entry.');
  const entry = value as Record<string, unknown>;
  if (
    !isFiniteNonNegative(entry.cs) ||
    !isFiniteNonNegative(entry.ip) ||
    !isFiniteNonNegative(entry.physicalAddress) ||
    !isFiniteNonNegative(entry.byte)
  ) {
    throw new EngineError('corrupt', 'Invalid queue entry fields.');
  }
  return {
    cs: entry.cs,
    ip: entry.ip,
    physicalAddress: entry.physicalAddress,
    byte: entry.byte,
  };
}

function parsePipelineEvent(value: unknown): PipelineEvent {
  if (!value || typeof value !== 'object') throw new EngineError('corrupt', 'Invalid pipeline event.');
  const event = value as Record<string, unknown>;
  switch (event.type) {
    case 'fetch':
      if (
        !isFiniteNonNegative(event.cs) ||
        !isFiniteNonNegative(event.offset) ||
        !Array.isArray(event.bytes) ||
        !event.bytes.every(isFiniteNonNegative)
      ) {
        throw new EngineError('corrupt', 'Invalid pipeline fetch event fields.');
      }
      return { type: 'fetch', cs: event.cs, offset: event.offset, bytes: event.bytes };
    case 'consume':
      if (
        !isFiniteNonNegative(event.cs) ||
        !isFiniteNonNegative(event.ip) ||
        !isFiniteNonNegative(event.physicalAddress) ||
        !isFiniteNonNegative(event.byte)
      ) {
        throw new EngineError('corrupt', 'Invalid pipeline consume event fields.');
      }
      return {
        type: 'consume',
        cs: event.cs,
        ip: event.ip,
        physicalAddress: event.physicalAddress,
        byte: event.byte,
      };
    case 'flush':
      if (
        !isFiniteNonNegative(event.cs) ||
        !isFiniteNonNegative(event.target) ||
        !isFiniteNonNegative(event.discarded)
      ) {
        throw new EngineError('corrupt', 'Invalid pipeline flush event fields.');
      }
      return { type: 'flush', cs: event.cs, target: event.target, discarded: event.discarded };
    default:
      throw new EngineError('corrupt', 'Unknown pipeline event type.');
  }
}

function parsePipeline(value: unknown): PipelineState | null {
  if (value === undefined || value === null) return null;
  if (typeof value !== 'object') throw new EngineError('corrupt', 'Invalid pipeline state.');
  const p = value as Record<string, unknown>;
  if (
    typeof p.stage !== 'string' ||
    !(p.instructionAddress === null || isFiniteNonNegative(p.instructionAddress)) ||
    !(p.instruction === null || typeof p.instruction === 'string') ||
    !Array.isArray(p.bytes) ||
    !p.bytes.every(isFiniteNonNegative) ||
    !p.queue ||
    typeof p.queue !== 'object'
  ) {
    throw new EngineError('corrupt', 'Invalid pipeline metadata.');
  }
  const q = p.queue as Record<string, unknown>;
  if (
    !isFiniteNonNegative(q.capacity) ||
    !isFiniteNonNegative(q.length) ||
    !isFiniteNonNegative(q.fetchSegment) ||
    !isFiniteNonNegative(q.nextFetchOffset) ||
    !isFiniteNonNegative(q.fetchCount) ||
    !isFiniteNonNegative(q.fetchedBytes) ||
    !isFiniteNonNegative(q.consumedBytes) ||
    !isFiniteNonNegative(q.flushCount) ||
    !isFiniteNonNegative(q.emptyWaitCount) ||
    !Array.isArray(q.entries) ||
    !Array.isArray(q.events)
  ) {
    throw new EngineError('corrupt', 'Invalid prefetch queue metadata.');
  }
  let lastFetch: FetchEvent | null = null;
  if (q.lastFetch !== null && q.lastFetch !== undefined) {
    if (typeof q.lastFetch !== 'object') throw new EngineError('corrupt', 'Invalid lastFetch event.');
    const fetch = q.lastFetch as Record<string, unknown>;
    if (
      !isFiniteNonNegative(fetch.cs) ||
      !isFiniteNonNegative(fetch.offset) ||
      !Array.isArray(fetch.bytes) ||
      !fetch.bytes.every(isFiniteNonNegative)
    ) {
      throw new EngineError('corrupt', 'Invalid lastFetch fields.');
    }
    lastFetch = { cs: fetch.cs, offset: fetch.offset, bytes: fetch.bytes };
  }
  let lastFlush: FlushEvent | null = null;
  if (q.lastFlush !== null && q.lastFlush !== undefined) {
    if (typeof q.lastFlush !== 'object') throw new EngineError('corrupt', 'Invalid lastFlush event.');
    const flush = q.lastFlush as Record<string, unknown>;
    if (
      !isFiniteNonNegative(flush.cs) ||
      !isFiniteNonNegative(flush.target) ||
      !isFiniteNonNegative(flush.discarded)
    ) {
      throw new EngineError('corrupt', 'Invalid lastFlush fields.');
    }
    lastFlush = { cs: flush.cs, target: flush.target, discarded: flush.discarded };
  }
  const lastConsumed =
    q.lastConsumed === null || q.lastConsumed === undefined ? null : parseQueueEntry(q.lastConsumed);
  return {
    stage: p.stage,
    instructionAddress: p.instructionAddress as number | null,
    instruction: p.instruction as string | null,
    bytes: p.bytes,
    queue: {
      capacity: q.capacity,
      length: q.length,
      fetchSegment: q.fetchSegment,
      nextFetchOffset: q.nextFetchOffset,
      fetchCount: q.fetchCount,
      fetchedBytes: q.fetchedBytes,
      consumedBytes: q.consumedBytes,
      flushCount: q.flushCount,
      emptyWaitCount: q.emptyWaitCount,
      entries: q.entries.map(parseQueueEntry),
      lastFetch,
      lastFlush,
      lastConsumed,
      events: q.events.map(parsePipelineEvent),
    },
  };
}

function isByte(value: unknown): value is number {
  return typeof value === 'number' && Number.isInteger(value) && value >= 0 && value <= 255;
}

function encodeDosInput(input: string): Uint8Array {
  const bytes = new Uint8Array(input.length);
  for (let index = 0; index < input.length; index += 1) {
    const code = input.charCodeAt(index);
    if (code > 0xff) {
      throw new EngineError(
        'runtime',
        `Unsupported DOS character U+${code.toString(16).toUpperCase().padStart(4, '0')}: expected a single-byte value (0x00–0xFF).`,
      );
    }
    bytes[index] = code;
  }
  return bytes;
}

function parsePendingInput(value: unknown): PendingInput | null {
  if (value === undefined || value === null) return null;
  if (typeof value !== 'object') throw new EngineError('corrupt', 'Invalid pending input state.');
  const input = value as Record<string, unknown>;
  const hasInitialBytes = input.initialBytes !== undefined;
  if (
    (input.kind !== 'char-echo' && input.kind !== 'char-no-echo' && input.kind !== 'buffered-line') ||
    typeof input.echo !== 'boolean' ||
    !isFiniteNonNegative(input.maxLength) ||
    !(input.bufferSegment === null || isFiniteNonNegative(input.bufferSegment)) ||
    !(input.bufferOffset === null || isFiniteNonNegative(input.bufferOffset)) ||
    !isFiniteNonNegative(input.instructionAddress) ||
    (hasInitialBytes && (!Array.isArray(input.initialBytes) || !input.initialBytes.every(isByte)))
  ) {
    throw new EngineError('corrupt', 'Invalid pending input fields.');
  }
  return {
    kind: input.kind,
    echo: input.echo,
    maxLength: input.maxLength,
    bufferSegment: input.bufferSegment as number | null,
    bufferOffset: input.bufferOffset as number | null,
    instructionAddress: input.instructionAddress,
    initialBytes: hasInitialBytes ? (input.initialBytes as number[]) : [],
  };
}

function parseSessionState(payload: unknown): SessionState {
  if (!payload || typeof payload !== 'object') {
    throw new EngineError('corrupt', 'Invalid session response.');
  }
  const record = payload as Record<string, unknown>;
  if (record.kind === 'no-session') {
    return record as unknown as SessionState;
  }
  return {
    ...(record as unknown as SessionState),
    pipeline: parsePipeline(record.pipeline),
    pendingInput: parsePendingInput(record.pendingInput),
  };
}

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
  engine_encode: (pointer: number, length: number) => number;
  engine_session_state: () => number;
  engine_step: () => number;
  engine_step_back: () => number;
  engine_submit_input: (pointer: number, length: number) => number;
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
      'engine_alloc', 'engine_dealloc', 'engine_assemble', 'engine_encode', 'engine_session_state',
      'engine_step', 'engine_step_back', 'engine_submit_input', 'engine_apply_source', 'engine_run', 'engine_continue', 'engine_reset',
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

  /** Encode source without changing the current execution checkpoint. */
  encode(source: string): MachineImage {
    const bytes = encoder.encode(source || '\n');
    const pointer = this.exports.engine_alloc(bytes.length);
    if (!pointer) throw new EngineError('runtime', 'The engine could not allocate source memory.');
    try {
      new Uint8Array(this.exports.memory.buffer, pointer, bytes.length).set(bytes);
      return decodeImage(this.take(this.exports.engine_encode(pointer, bytes.length)));
    } finally { this.exports.engine_dealloc(pointer, bytes.length); }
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
    return parseSessionState(this.take(this.exports.engine_step_back()));
  }

  sessionState(): SessionState {
    return parseSessionState(this.take(this.exports.engine_session_state()));
  }

  step(): SessionState {
    return parseSessionState(this.take(this.exports.engine_step()));
  }

  submitInput(input: string | Uint8Array): SessionState {
    const bytes = typeof input === 'string' ? encodeDosInput(input) : input;
    const decode = (pointer: number): SessionState => {
      const payload = this.take(this.exports.engine_submit_input(pointer, bytes.length)) as Record<string, unknown>;
      if (payload && typeof payload.kind === 'string' && payload.kind !== 'no-session') {
        throw new EngineError('runtime', String(payload.message ?? 'Input submission failed.'));
      }
      return parseSessionState(payload);
    };
    if (bytes.length === 0) return decode(0);
    const pointer = this.exports.engine_alloc(bytes.length);
    if (!pointer) throw new EngineError('runtime', 'The engine could not allocate input memory.');
    try {
      new Uint8Array(this.exports.memory.buffer, pointer, bytes.length).set(bytes);
      return decode(pointer);
    } finally {
      this.exports.engine_dealloc(pointer, bytes.length);
    }
  }

  run(steps: number): SessionState {
    return parseSessionState(this.take(this.exports.engine_run(steps)));
  }

  continueRunning(): SessionState {
    return parseSessionState(this.take(this.exports.engine_continue()));
  }

  reset(): SessionState {
    return parseSessionState(this.take(this.exports.engine_reset()));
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
    return parseSessionState(this.take(this.exports.engine_set_history_limit(limit)));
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
