import { useEffect, useRef } from 'react';
import type { StepRecord } from '../engine';
import { hex, hexAddress, hexByte } from '../format';
import { ValueInspector } from './ValueInspector';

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
const BYTE_REGISTERS = ['AH', 'AL', 'BH', 'BL', 'CH', 'CL', 'DH', 'DL'];

function Changes({ record }: { record: StepRecord }) {
  return (
    <>
      {record.registerChanges.map((change) => (
        <span key={change.register}>
          {change.register}:
          <ValueInspector
            label={`${change.register} after`}
            value={change.after}
            width={BYTE_REGISTERS.includes(change.register) ? 8 : 16}
          >
            {hex(change.after)}
          </ValueInspector>{' '}
        </span>
      ))}
      {record.flagChanges.map((change) => (
        <span key={change.flag}>
          {change.flag}={change.after ? 1 : 0}{' '}
        </span>
      ))}
      {record.memoryChanges.slice(0, 2).map((change) => (
        <span key={change.address}>
          <ValueInspector label="Memory address" value={change.address} width={20} address>
            {hexAddress(change.address)}
          </ValueInspector>
          =
          <ValueInspector label="Memory after" value={change.after} width={8}>
            {hexByte(change.after)}
          </ValueInspector>{' '}
        </span>
      ))}
      {record.memoryChanges.length > 2 && `+${record.memoryChanges.length - 2}`}
    </>
  );
}

/** Bounded execution history, newest last, as reported by the engine. */
export function HistoryPanel({
  history,
  limit,
  dropped,
  onLimit,
  onSelect,
  status,
  revision,
  dirty,
}: Props) {
  const scroller = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const node = scroller.current;
    if (node) node.scrollTop = node.scrollHeight;
  }, [history.length]);

  return (
    <section className="panel history-panel" aria-label="Execution history">
      <div className="panel-heading">
        <div className="panel-title">
          <strong>Execution history</strong>
          <span className="tag">
            {history.length} step{history.length === 1 ? '' : 's'}
          </span>
        </div>
        <label className="history-limit">
          keep
          <select
            value={limit}
            onChange={(event) => onLimit(Number(event.target.value))}
            aria-label="History retention limit"
          >
            {LIMIT_OPTIONS.map((option) => (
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
            {status === 'no program'
              ? 'Assemble a program, then step it to record history.'
              : 'No instructions executed yet.'}
          </p>
        ) : (
          <table className="history-table">
            <thead>
              <tr>
                <th scope="col">#</th>
                <th scope="col">Addr</th>
                <th scope="col">Instruction</th>
                <th scope="col">IP</th>
                <th scope="col">Changes</th>
              </tr>
            </thead>
            <tbody>
              {history.map((record, index) => {
                const hasChanges =
                  record.registerChanges.length +
                    record.flagChanges.length +
                    record.memoryChanges.length >
                  0;
                const head = index === history.length - 1;
                return (
                  <tr
                    key={`${record.address}-${record.ipBefore}-${index}`}
                    aria-current={head ? 'step' : undefined}
                  >
                    <td className="mono muted">{index + 1}</td>
                    <td className="mono">{hexAddress(record.address, 4)}</td>
                    <td>
                      <button
                        type="button"
                        className="history-instruction"
                        disabled={dirty || record.revision !== revision}
                        title={
                          dirty || record.revision !== revision
                            ? 'Location belongs to an earlier source revision'
                            : 'Go to source'
                        }
                        onClick={() => onSelect(record.line, record.column)}
                      >
                        <span className="mnemonic">{record.mnemonic}</span>
                        <span className="mono muted">
                          {dirty || record.revision !== revision
                            ? ` · revision ${record.revision}`
                            : ` L${record.line}`}
                        </span>
                      </button>
                    </td>
                    <td className="mono">
                      {hex(record.ipBefore)}→{hex(record.ipAfter)}
                    </td>
                    <td className="mono changes">
                      {hasChanges ? <Changes record={record} /> : <span className="muted">—</span>}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>

      <p className="memory-foot">
        Retaining the last {limit} steps
        {dropped > 0 ? ` · ${dropped} older step${dropped === 1 ? '' : 's'} discarded` : ''} ·
        newest step highlighted
      </p>
    </section>
  );
}
