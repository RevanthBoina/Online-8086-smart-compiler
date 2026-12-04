import type { Compiler } from '../useCompiler';

type Props = { compiler: Compiler };
export function Controls({ compiler: c }: Props) {
  const label = c.running ? 'Pause' : c.session && c.session.stepCount > 0 ? 'Continue' : 'Run';
  return <div className="controls" role="toolbar" aria-label="Compiler and execution controls">
    <button className="btn primary" data-testid="control-assemble" onClick={c.assemble} disabled={!c.canAssemble}>Assemble</button>
    <button className="btn" data-testid="control-run" onClick={c.running ? c.pause : c.run} disabled={!c.running && !c.canRun}>{label}</button>
    <button className="btn" data-testid="control-step" onClick={c.step} disabled={!c.canStep}>Step</button>
    <button className="btn" data-testid="control-reset" onClick={c.reset} disabled={!c.canReset}>Reset</button>
    <div className="run-state" role="status">{c.running ? 'running' : c.session?.status ?? 'no program'}{c.session?.terminated ? ` (exit ${c.session.exitCode})` : ''} · {c.session?.stepCount ?? 0} steps</div>
  </div>;
}
