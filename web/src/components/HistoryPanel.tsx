import { useEffect, useRef } from 'react';
import type { StepRecord } from '../engine';
import { hex, hexAddress, hexByte } from '../format';

type Props = {
  history: StepRecord[];
  limit: number;
  dropped: number;
  onLimit: (limit: number) => void;
  onSelect: (line: number, column: number) => void;
  status: string;
  revision: number;
  dirty: boolean;
};

const LIMIT_OPTIONS = [16, 32, 64, 128, 256];

function changes(record: StepRecord): string {
  const registers = record.registerChanges.map(change => `${change.register}:${hex(change.after)}`).join(' ');
  const flags = record.flagChanges.map(change => `${change.flag}=${change.after ? 1 : 0}`).join(' ');
  const memory = record.memoryChanges
    .slice(0, 2)
    .map(change => `${hexAddress(change.address, 4)}=${hexByte(change.after)}`)
    .join(' ');
  const extra = record.memoryChanges.length > 2 ? ` +${record.memoryChanges.length - 2}` : '';
  return [registers, flags, memory ? `${memory}${extra}` : ''].filter(Boolean).join(' · ');
}

/** Bounded execution history, newest last, as reported by the engine. */
export function HistoryPanel({ history, limit, dropped, onLimit, onSelect, status, revision, dirty }: Props) {
  const scroller = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const node = scroller.current;
    if (node) node.scrollTop = node.scrollHeight;
  }, [history.length]);

  return (
    <section className="panel history-panel" aria-label="Execution history">
      <div className="panel-heading">
        <strong>Execution history</strong>
        <label className="history-limit">
          keep
          <select value={limit} onChange={event => onLimit(Number(event.target.value))} aria-label="History retention limit">
            {LIMIT_OPTIONS.map(option => (
              <option key={option} value={option}>
                {option}
              </option>
            ))}
          </select>
        </label>
      </div>

      <div className="history-body" ref={scroller}>
        {history.length === 0 ? (
          <p className="muted small">
            {status === 'no program' ? 'Assemble a program, then step it to record history.' : 'No instructions executed yet.'}
          </p>
        ) : (
          <table className="history-table">
            <thead>
              <tr>
                <th>#</th>
                <th>Addr</th>
                <th>Instruction</th>
                <th>IP</th>
                <th>Changes</th>
              </tr>
            </thead>
            <tbody>
              {history.map((record, index) => {
                const summary = changes(record);
                return (
                  <tr key={`${record.address}-${record.ipBefore}-${index}`}>
                    <td className="mono muted">{index + 1}</td>
                    <td className="mono">{hexAddress(record.address, 4)}</td>
                    <td>
                      <button type="button" className="history-instruction" disabled={dirty || record.revision !== revision} title={dirty || record.revision !== revision ? 'Location belongs to an earlier source revision' : 'Go to source'} onClick={() => onSelect(record.line, record.column)}>
                        <span className="mnemonic">{record.mnemonic}</span>
                        <span className="mono muted">{dirty || record.revision !== revision ? ` · revision ${record.revision}` : ` L${record.line}`}</span>
                      </button>
                    </td>
                    <td className="mono">
                      {hex(record.ipBefore)}→{hex(record.ipAfter)}
                    </td>
                    <td className="mono changes">{summary || <span className="muted">—</span>}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>

      <p className="memory-foot">
        Retaining the last {limit} steps{dropped > 0 ? ` · ${dropped} older step${dropped === 1 ? '' : 's'} discarded` : ''}
      </p>
    </section>
  );
}
