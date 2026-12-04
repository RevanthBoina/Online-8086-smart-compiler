/**
 * Headless engine harness used by the Playwright suite.
 *
 * It is a real page served by the production build, so the tests exercise the
 * same asset paths, the same WASM URL and the same host code as the compiler.
 */
import { loadEngine } from './src/engine';

const CANONICAL = `MOV AX, 5
MOV BX, 10
ADD AX, BX
MOV CX, AX
HLT
`;

type Result = Record<string, unknown>;

async function runCanonical(): Promise<Result> {
  const engine = await loadEngine();
  const report = engine.assemble(CANONICAL);
  const afterRun = engine.run(100);
  const afterStep = engine.reset();
  const stepped = engine.step();
  const memory = engine.readMemory(0, 16);
  const history = engine.history();
  const leakCheck = (() => {
    for (let index = 0; index < 10; index += 1) engine.sessionState();
    return engine.liveAllocations();
  })();
  return {
    abiVersion: engine.abiVersion,
    assembled: report.success,
    diagnostics: report.diagnostics,
    status: afterRun.status,
    ax: afterRun.registers.ax,
    bx: afterRun.registers.bx,
    cx: afterRun.registers.cx,
    ip: afterRun.ip,
    stepCount: afterRun.stepCount,
    flags: afterRun.flags,
    resetStatus: afterStep.status,
    resetAx: afterStep.registers.ax,
    firstStepAx: stepped.registers.ax,
    firstStepIp: stepped.ip,
    memory: memory.bytes.slice(0, 8),
    historyLength: history?.history.length ?? 0,
    liveAllocations: leakCheck,
  };
}

declare global {
  interface Window {
    runHarness?: () => Promise<Result>;
  }
}

async function main() {
  const output = document.getElementById('output');
  const button = document.getElementById('run');
  const render = (payload: unknown) => {
    if (output) output.textContent = JSON.stringify(payload, null, 2);
  };

  const execute = async () => {
    try {
      const result = await runCanonical();
      render(result);
      return result;
    } catch (error) {
      const failure = { error: error instanceof Error ? error.message : String(error) };
      render(failure);
      return failure;
    }
  };

  window.runHarness = execute;
  button?.addEventListener('click', () => {
    void execute();
  });
  // Auto-run so `page.goto('/dev.html')` alone is enough.
  await execute();
}

void main();
