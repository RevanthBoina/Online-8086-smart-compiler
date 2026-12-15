import { describe, expect, it } from 'vitest';
import { ABI_VERSION, ENGINE_WASM_URL, Engine, EngineError, engineFromBytes, loadEngine } from './engine';
import { wasmBytes, stubWasmFetch } from '../tests/setup';

async function realEngine(): Promise<Engine> {
  return engineFromBytes(wasmBytes());
}

describe('engine module', () => {
  it('loads the real Rust WebAssembly module', async () => {
    const instance = await WebAssembly.instantiate(wasmBytes(), {});
    expect(instance.instance.exports.engine_abi_version).toBeTypeOf('function');
    expect((instance.instance.exports.engine_abi_version as () => number)()).toBe(ABI_VERSION);
  });

  it('reports a missing module instead of pretending to work', async () => {
    await expect(loadEngine('http://invalid/engine.wasm')).rejects.toMatchObject({ reason: 'missing' });
  });

  it('rejects an incompatible ABI', () => {
    const fake = {
      exports: { engine_abi_version: () => 1, memory: new WebAssembly.Memory({ initial: 1 }) },
    } as unknown as WebAssembly.Instance;
    expect(() => Engine.fromInstance(fake)).toThrow(EngineError);
    expect(() => Engine.fromInstance(fake)).toThrow(/Unsupported engine ABI v1/);
  });

  it('rejects a module that is missing exports', () => {
    const fake = {
      exports: { engine_abi_version: () => ABI_VERSION, memory: new WebAssembly.Memory({ initial: 1 }) },
    } as unknown as WebAssembly.Instance;
    expect(() => Engine.fromInstance(fake)).toThrow(/missing engine_alloc/);
  });

  it('does not request the unversioned public engine URL', () => {
    expect(ENGINE_WASM_URL).not.toBe(`${import.meta.env.BASE_URL}engine.wasm`);
    expect(ENGINE_WASM_URL).toMatch(/engine(?:-[\w-]+)?\.wasm/);
  });

  it('loads through fetch when the WASM URL resolves', async () => {
    const engine = await loadEngineWithFetch();
    expect(engine.abiVersion).toBe(4);
    expect(engine.memorySize).toBe(0x10_0000);
    expect(engine.hardStepLimit).toBe(1_000_000);
  });
});

async function loadEngineWithFetch(): Promise<Engine> {
  const original = globalThis.fetch;
  globalThis.fetch = stubWasmFetch() as unknown as typeof fetch;
  try {
    return await loadEngine();
  } finally {
    globalThis.fetch = original;
  }
}

describe('engine ABI v4', () => {
  it('encodes a golden image without changing the session', async () => {
    const engine = await realEngine();
    engine.assemble('MOV AX, 1\nHLT');
    engine.step();
    const before = engine.sessionState();
    const image = engine.encode('MOV AX, 1234h\nMOV BX, AX\nADD AX, BX\nHLT\nvalue: DB 0ABh, 0CDh\nwordval: DW 1234h');
    expect(Array.from(image.bytes)).toEqual([0xb8, 0x34, 0x12, 0x89, 0xc3, 0x01, 0xd8, 0xf4, 0xab, 0xcd, 0x34, 0x12]);
    expect(image).toMatchObject({ origin: 0, entry: 0, codeSize: 8, dataSize: 4 });
    expect(engine.sessionState()).toEqual(before);
    expect(() => engine.encode('MOV AX, unknown_symbol')).toThrow();
    expect(engine.sessionState()).toEqual(before);
    engine.dispose();
  });

  it('assembles source through the Rust assembler', async () => {
    const engine = await realEngine();
    const report = engine.assemble('MOV AX, 5\nMOV BX, 10\nADD AX, BX\nMOV CX, AX\nHLT');
    expect(report.success).toBe(true);
    expect(report.program?.instructionCount).toBe(5);
    expect(report.program?.codeSize).toBe(11);
    expect(report.program?.instructions[0]).toMatchObject({ address: 0, size: 3, mnemonic: 'MOV', line: 1 });
    engine.dispose();
  });

  it('accepts empty source without violating allocation lengths', async () => {
    const engine = await realEngine();
    expect(engine.assemble('').success).toBe(true);
    engine.dispose();
  });

  it('returns real diagnostics with source locations', async () => {
    const engine = await realEngine();
    const report = engine.assemble('MOV AX, 1\nSHL AX, 2');
    expect(report.success).toBe(false);
    const diagnostic = report.diagnostics[0];
    expect(diagnostic.code).toBe('E3009');
    expect(diagnostic.line).toBe(2);
    expect(diagnostic.column).toBe(9);
    // A failed assembly leaves no session behind.
    expect(engine.sessionState()).toMatchObject({ kind: 'no-session' });
    engine.dispose();
  });

  it('preserves a checkpoint on failed assembly and rejects incompatible edits', async () => {
    const engine = await realEngine();
    engine.assemble('MOV AX, 8\nMOV CX, 2\nDIV BL\nHLT');
    engine.run(10);
    expect(engine.sessionState().fault?.kind).toBe('division-error');
    expect(engine.assemble('MOV AX, [').success).toBe(false);
    expect(engine.sessionState().registers.ax).toBe(8);
    expect(engine.applySource('MOV AX, 8\nMOV CX, 2\nNOP\nHLT').applied).toBe(false);
    expect(engine.sessionState().registers.ax).toBe(8);
    expect(engine.applySource('MOV AX, 8\nMOV CX, 2\nDIV CL\nHLT').applied).toBe(true);
    expect(engine.run(10).registers.ax).toBe(4);
    expect(engine.stepBack().status).toBe('paused');
    engine.dispose();
  });

  it('steps one real instruction at a time', async () => {
    const engine = await realEngine();
    engine.assemble('MOV AX, 5\nADD AX, 10\nHLT');
    const first = engine.step();
    expect(first.status).toBe('running');
    expect(first.registers.ax).toBe(5);
    expect(first.ip).toBe(3);
    expect(first.lastStep?.mnemonic).toBe('MOV');
    const second = engine.step();
    expect(second.registers.ax).toBe(15);
    expect(second.flags.pf).toBe(true);
    engine.dispose();
  });

  it('runs a bounded burst and pauses resumably', async () => {
    const engine = await realEngine();
    engine.assemble('again: JMP again');
    const paused = engine.run(5);
    expect(paused.status).toBe('paused');
    expect(paused.resumable).toBe(true);
    expect(paused.stepCount).toBe(5);
    const resumed = engine.step();
    expect(resumed.stepCount).toBe(6);
    engine.dispose();
  });

  it('produces the canonical final state from the Rust interpreter', async () => {
    const engine = await realEngine();
    engine.assemble('MOV AX, 5\nMOV BX, 10\nADD AX, BX\nMOV CX, AX\nHLT');
    const state = engine.run(100);
    expect(state.status).toBe('halted');
    expect(state.registers.ax).toBe(0x000f);
    expect(state.registers.bx).toBe(0x000a);
    expect(state.registers.cx).toBe(0x000f);
    expect(state.halted).toBe(true);
    engine.dispose();
  });

  it('reads actual memory bytes and change records', async () => {
    const engine = await realEngine();
    engine.assemble('value: DW 1234h\nMOV WORD PTR [20h], 0ABCDh\nHLT');
    const window = engine.readMemory(0, 8);
    expect(window.bytes.slice(0, 2)).toEqual([0x34, 0x12]);
    const state = engine.step();
    expect(state.lastStep?.memoryChanges).toEqual([
      { address: 0x20, before: 0, after: 0xcd },
      { address: 0x21, before: 0, after: 0xab },
    ]);
    expect(engine.readMemory(0, 100_000).length).toBe(4096);
    engine.dispose();
  });

  it('propagates runtime faults and unsupported instructions', async () => {
    const engine = await realEngine();
    engine.assemble('MOV AX, 1\nDIV BL');
    const state = engine.run(10);
    expect(state.status).toBe('faulted');
    expect(state.fault?.kind).toBe('division-error');
    expect(state.fault?.line?.line).toBe(2);
    expect(state.resumable).toBe(false);
    engine.dispose();
  });

  it('resets to a clean execution state', async () => {
    const engine = await realEngine();
    engine.assemble('MOV AX, 5\nHLT');
    engine.run(10);
    const reset = engine.reset();
    expect(reset.status).toBe('ready');
    expect(reset.registers.ax).toBe(0);
    expect(reset.stepCount).toBe(0);
    expect(reset.historyLength).toBe(0);
    engine.dispose();
  });

  it('keeps history bounded and configurable', async () => {
    const engine = await realEngine();
    engine.assemble('again: JMP again');
    engine.run(20);
    const trimmed = engine.setHistoryLimit(4);
    expect(trimmed.historyLimit).toBe(4);
    const history = engine.history();
    expect(history?.history.length).toBe(4);
    expect(history?.droppedHistory).toBeGreaterThanOrEqual(16);
    engine.dispose();
  });

  it('does not leak allocations across calls', async () => {
    const engine = await realEngine();
    for (let index = 0; index < 25; index += 1) {
      engine.assemble('MOV AX, 1\nHLT');
      engine.sessionState();
      engine.readMemory(0, 16);
      expect(engine.liveAllocations()).toBeLessThanOrEqual(1);
    }
    engine.dispose();
    expect(engine.liveAllocations()).toBe(0);
  });

  it('exposes pipeline state and restores it on step back', async () => {
    const engine = await realEngine();
    engine.assemble('CMP AX, 0\nJE target\nNOP\ntarget: MOV BX, 7\nHLT');
    const initial = engine.sessionState();
    expect(initial.pipeline?.stage).toBe('ready');
    expect(initial.pipeline?.queue.capacity).toBe(6);
    expect(initial.pipeline?.queue.length).toBe(0);
    expect(initial.pipeline?.queue.events).toEqual([]);

    const afterCmp = engine.step();
    expect(afterCmp.pipeline?.instruction).toBe('CMP');
    expect(afterCmp.pipeline?.queue.fetchedBytes).toBeGreaterThan(0);
    expect(afterCmp.pipeline?.queue.consumedBytes).toBe(4);
    expect(afterCmp.pipeline?.queue.flushCount).toBe(0);
    const cmpEvents = afterCmp.pipeline?.queue.events ?? [];
    expect(cmpEvents.length).toBeGreaterThan(0);
    expect(cmpEvents[0]?.type).toBe('fetch');
    expect(cmpEvents.filter(event => event.type === 'consume')).toHaveLength(4);
    expect(cmpEvents.some(event => event.type === 'flush')).toBe(false);

    const afterJump = engine.step();
    expect(afterJump.pipeline?.queue.flushCount).toBe(1);
    expect(afterJump.pipeline?.queue.lastFlush?.discarded).toBeGreaterThan(0);
    expect(afterJump.pipeline?.queue.entries).toHaveLength(0);
    const jumpEvents = afterJump.pipeline?.queue.events ?? [];
    expect(jumpEvents.at(-1)).toEqual({
      type: 'flush',
      cs: 0,
      target: afterJump.ip,
      discarded: afterJump.pipeline?.queue.lastFlush?.discarded,
    });
    expect(jumpEvents.slice(0, cmpEvents.length)).toEqual(cmpEvents);

    const rewound = engine.stepBack();
    expect(rewound.pipeline).toEqual(afterCmp.pipeline);
    expect(rewound.pipeline?.queue.events).toEqual(cmpEvents);
    engine.dispose();
  });

  it('handles interactive DOS keyboard input across the WASM boundary', async () => {
    const engine = await realEngine();
    engine.assemble("buf: DB 4, 2, 'H', 'I', 0, 0\nMOV AH, 01h\nINT 21h\nMOV DX, OFFSET buf\nMOV AH, 0Ah\nINT 21h\nHLT");
    const waitChar = engine.run(10);
    expect(waitChar.status).toBe('waiting-for-input');
    expect(waitChar.pendingInput?.kind).toBe('char-echo');
    expect(waitChar.pendingInput?.initialBytes).toEqual([]);
    expect(() => engine.submitInput('€')).toThrow(EngineError);
    expect(engine.sessionState().pendingInput?.kind).toBe('char-echo');
    const afterChar = engine.submitInput('Q');
    expect(afterChar.registers.al).toBe(0x51);
    expect(afterChar.output).toBe('Q');
    expect(afterChar.pendingInput).toBeNull();

    const waitLine = engine.run(10);
    expect(waitLine.status).toBe('waiting-for-input');
    expect(waitLine.pendingInput?.kind).toBe('buffered-line');
    expect(waitLine.pendingInput?.maxLength).toBe(3);
    expect(waitLine.pendingInput?.initialBytes).toEqual([0x48, 0x49]);
    expect(() => engine.submitInput('A€')).toThrow(EngineError);
    expect(engine.sessionState().pendingInput?.initialBytes).toEqual([0x48, 0x49]);
    const afterLine = engine.submitInput('AéZ');
    expect(afterLine.lastStep?.memoryChanges.length).toBeGreaterThan(0);
    expect(engine.readMemory(0, 6).bytes).toEqual([4, 3, 0x41, 0xe9, 0x5a, 0x0d]);
    expect(engine.run(10).status).toBe('halted');
    engine.dispose();
  });
});
