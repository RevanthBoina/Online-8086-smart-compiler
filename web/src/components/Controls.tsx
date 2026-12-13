import type { Compiler } from '../useCompiler';
import { SPEEDS } from '../useCompiler';

type Props = { compiler: Compiler };

/**
 * Primary execution actions, grouped by intent: build the source, drive the
 * session, then tear it down. Labels, enabled states and handlers are the
 * compiler's own; only the arrangement is presentational.
 */
export function Controls({ compiler: c }: Props) {
  const label = c.running ? 'Pause' : c.session && c.session.stepCount > 0 ? 'Continue' : 'Run';
  return (
    <div className="controls" role="toolbar" aria-label="Compiler and execution controls">
      <div className="control-group" role="group" aria-label="Build">
        <button
          className="btn primary"
          data-testid="control-assemble"
          onClick={c.assemble}
          disabled={!c.canAssemble}
        >
          Assemble
        </button>
      </div>
      <div className="control-group" role="group" aria-label="Execute">
        <button
          className="btn"
          data-testid="control-run"
          onClick={c.running ? c.pause : c.run}
          disabled={!c.running && !c.canRun}
        >
          {label}
        </button>
        <button className="btn" data-testid="control-step" onClick={c.step} disabled={!c.canStep}>
          Step
        </button>
        <button
          className="btn"
          data-testid="control-back"
          onClick={c.stepBack}
          disabled={!c.canStepBack}
        >
          Step Back
        </button>
      </div>
      <div className="control-group" role="group" aria-label="Session">
        <button
          className="btn"
          data-testid="control-reset"
          onClick={c.reset}
          disabled={!c.canReset}
        >
          Reset
        </button>
      </div>
      {c.dirty && (
        <button
          className="btn primary"
          data-testid="control-apply"
          onClick={c.applyChanges}
          disabled={!c.canApply}
        >
          {c.applyLabel}
        </button>
      )}
    </div>
  );
}

/** Less frequently used execution settings and live state stay below the editor. */
export function ExecutionOptions({ compiler: c }: Props) {
  return (
    <div className="execution-options">
      <label className="speed-control">
        <span>Speed</span>
        <input
          type="range"
          aria-label="Execution speed"
          aria-valuetext={`${c.speed} instructions per second`}
          min="0"
          max={SPEEDS.length - 1}
          step="1"
          value={SPEEDS.indexOf(c.speed as (typeof SPEEDS)[number])}
          onChange={(event) => c.setSpeed(SPEEDS[Number(event.target.value)])}
        />
        <span>{c.speed.toLocaleString()} instr/s</span>
      </label>
      <div className="run-state" role="status">
        {c.dirty ? 'Unapplied changes · ' : ''}
        {c.running ? 'running' : (c.session?.status ?? 'no program')}
        {c.session?.terminated ? ` (exit ${c.session.exitCode})` : ''} · {c.session?.stepCount ?? 0}{' '}
        steps
      </div>
    </div>
  );
}
