import type { Compiler } from '../useCompiler';

type Props = { compiler: Compiler };

/** Compiler and execution controls. Every enabled button calls the engine. */
export function Controls({ compiler }: Props) {
  const { busy, canAssemble, canStep, canRun, canContinue, canReset, session, assemble, step, run, continueRunning, reset } =
    compiler;
  const status = session?.status ?? 'no program';

  return (
    <div className="controls" role="toolbar" aria-label="Compiler and execution controls">
      <button type="button" className="btn primary" data-testid="control-assemble" onClick={assemble} disabled={!canAssemble || busy}>
        <span aria-hidden="true">⚙</span> Assemble
      </button>
      <span className="control-divider" aria-hidden="true" />
      <button type="button" className="btn" data-testid="control-step" onClick={step} disabled={!canStep || busy}>
        <span aria-hidden="true">⇥</span> Step
      </button>
      <button type="button" className="btn" data-testid="control-run" onClick={run} disabled={!canRun || busy}>
        <span aria-hidden="true">▶</span> Run {compiler.session?.resumable ? '40' : ''}
      </button>
      <button type="button" className="btn" data-testid="control-continue" onClick={continueRunning} disabled={!canContinue || busy}>
        <span aria-hidden="true">⏩</span> Continue
      </button>
      <span className="control-divider" aria-hidden="true" />
      <button type="button" className="btn ghost" data-testid="control-reset" onClick={reset} disabled={!canReset || busy}>
        <span aria-hidden="true">⟲</span> Reset
      </button>
      <div className={`run-state ${session?.resumable ? 'live' : 'idle'}`} aria-live="polite">
        <span className="run-state-dot" aria-hidden="true" />
        {status}
      </div>
    </div>
  );
}
