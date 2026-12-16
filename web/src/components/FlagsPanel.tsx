import type { Flags } from '../engine';

type Props = {
  flags: Flags | null;
  changed: Set<string>;
};

const FLAG_ROWS: Array<{ id: keyof Flags; label: string; name: string; hint: string }> = [
  { id: 'cf', label: 'CF', name: 'Carry', hint: 'unsigned carry out / borrow' },
  { id: 'pf', label: 'PF', name: 'Parity', hint: 'even low byte parity' },
  { id: 'af', label: 'AF', name: 'Auxiliary', hint: 'carry out of bit 3' },
  { id: 'zf', label: 'ZF', name: 'Zero', hint: 'result is zero' },
  { id: 'sf', label: 'SF', name: 'Sign', hint: 'top bit of the result' },
  { id: 'of', label: 'OF', name: 'Overflow', hint: 'signed overflow' },
  { id: 'if', label: 'IF', name: 'Interrupt', hint: 'maskable interrupts enabled' },
  { id: 'df', label: 'DF', name: 'Direction', hint: 'string operation direction' },
  { id: 'tf', label: 'TF', name: 'Trap', hint: 'single-step trap mode' },
];

/** The status and control flags, exactly as the Rust engine reports them. */
export function FlagsPanel({ flags, changed }: Props) {
  const active = flags ? FLAG_ROWS.filter(row => flags[row.id]).length : 0;
  return (
    <section className="panel flags-panel" aria-label="CPU flags">
      <div className="panel-heading">
        <div className="panel-title">
          <strong>Flags</strong>
          <span className="tag">status</span>
        </div>
        <span className="panel-meta">{flags ? `${active} of ${FLAG_ROWS.length} set` : '—'}</span>
      </div>
      <div className="panel-body">
        <div className="flag-grid">
          {FLAG_ROWS.map(row => {
            const on = flags ? flags[row.id] : false;
            return (
              <div
                key={row.id}
                className={`flag ${on ? 'on' : 'off'} ${changed.has(row.label) ? 'changed' : ''}`}
                data-testid={`flag-${row.label}`}
                title={`${row.name} — ${row.hint}`}
                aria-label={`${row.label} ${row.name} = ${on ? 1 : 0}`}
              >
                <span className="flag-id">{row.label}</span>
                <span className="flag-state" aria-hidden="true">{on ? '1' : '0'}</span>
                <span className="flag-name">{row.name}</span>
              </div>
            );
          })}
        </div>
        {!flags ? <p className="memory-foot">Assemble a program to read the flag register.</p> : null}
      </div>
    </section>
  );
}
