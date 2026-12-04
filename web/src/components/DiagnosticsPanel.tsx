import type { AssemblyReport, Diagnostic, RuntimeFault } from '../engine';
import { hexAddress } from '../format';

type Props = {
  report: AssemblyReport | null;
  fault: RuntimeFault | null;
  busy: boolean;
  error: string | null;
  onSelect: (line: number, column: number) => void;
};

function DiagnosticRow({ diagnostic, onSelect }: { diagnostic: Diagnostic; onSelect: Props['onSelect'] }) {
  return (
    <li>
      <button
        type="button"
        className={`diag ${diagnostic.severity}`}
        onClick={() => onSelect(diagnostic.line, diagnostic.column)}
        title={`Jump to line ${diagnostic.line}, column ${diagnostic.column}`}
      >
        <span className="diag-code">{diagnostic.code}</span>
        <span className="diag-body">
          <span className="diag-message">{diagnostic.message}</span>
          <span className="diag-location">
            line {diagnostic.line}, column {diagnostic.column}
          </span>
        </span>
        <span className="diag-severity">{diagnostic.severity}</span>
      </button>
    </li>
  );
}

/** Assembly diagnostics, runtime faults and console output. */
export function DiagnosticsPanel({ report, fault, busy, error, onSelect }: Props) {
  const diagnostics = report?.diagnostics ?? [];
  const faultLine = fault?.line ?? null;
  const errors = diagnostics.filter(diagnostic => diagnostic.severity === 'error');
  const warnings = diagnostics.filter(diagnostic => diagnostic.severity === 'warning');

  let summary: { tone: string; title: string; detail: string };
  if (!report) {
    summary = {
      tone: 'idle',
      title: 'No build yet',
      detail: 'Press Assemble to compile with the Rust assembler.',
    };
  } else if (report.success) {
    summary = {
      tone: 'ok',
      title: 'Assembly succeeded',
      detail: `${report.program?.instructionCount ?? 0} instructions · ${report.program?.codeSize ?? 0} bytes of code · ${report.symbols.length} symbols`,
    };
  } else {
    summary = {
      tone: 'bad',
      title: `Assembly failed · ${errors.length} error${errors.length === 1 ? '' : 's'}`,
      detail: 'Fix the diagnostics below; nothing was executed.',
    };
  }

  return (
    <section className="panel diagnostics-panel" aria-label="Diagnostics and output">
      <div className="panel-heading">
        <strong>Diagnostics &amp; output</strong>
        <span className="tag">{busy ? 'working' : 'idle'}</span>
      </div>

      <div className={`build-summary ${summary.tone}`} aria-live="polite" data-testid="build-summary">
        <span className="build-dot" aria-hidden="true" />
        <div>
          <strong>{summary.title}</strong>
          <p>{summary.detail}</p>
        </div>
      </div>

      {fault ? (
        <div className="runtime-fault" role="alert" data-testid="runtime-fault">
          <div className="fault-head">
            <span className="fault-kind">{fault.kind}</span>
            {fault.address !== null ? <span className="mono muted">offset {hexAddress(fault.address)}</span> : null}
          </div>
          <p>{fault.message}</p>
          {faultLine ? (
            <button type="button" className="link" onClick={() => onSelect(faultLine.line, faultLine.column)}>
              Go to line {faultLine.line}, column {faultLine.column}
            </button>
          ) : null}
        </div>
      ) : null}

      {error ? (
        <div className="runtime-fault" role="alert">
          <div className="fault-head">
            <span className="fault-kind">engine-error</span>
          </div>
          <p>{error}</p>
        </div>
      ) : null}

      {diagnostics.length > 0 ? (
        <ul className="diagnostic-list" data-testid="diagnostics">
          {[...errors, ...warnings].map((diagnostic, index) => (
            <DiagnosticRow key={`${diagnostic.code}-${index}`} diagnostic={diagnostic} onSelect={onSelect} />
          ))}
        </ul>
      ) : null}

      <div className="console" aria-label="Program output console">
        <p className="console-label">Console</p>
        {report?.success ? (
          <p className="mono muted">
            Assembled {report.program?.instructionCount ?? 0} instructions at entry {hexAddress(report.program?.entry ?? 0)}.
            This instruction subset performs no I/O, so the console stays empty until interrupts are implemented.
          </p>
        ) : (
          <p className="mono muted">No program output.</p>
        )}
      </div>
    </section>
  );
}
