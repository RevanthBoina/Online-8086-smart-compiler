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
];

/** The six status flags, exactly as the Rust engine reports them. */
export function FlagsPanel({ flags, changed }: Props) {
  return (
    <section className="panel flags-panel" aria-label="CPU flags">
      <div className="panel-heading">
        <strong>Flags</strong>
        <span className="tag">status</span>
      </div>
      <div className="panel-body">
        <div className="flag-grid">
          {FLAG_ROWS.map(row => {
            const active = flags ? flags[row.id] : false;
            return (
              <div
                key={row.id}
                className={`flag ${active ? 'on' : 'off'} ${changed.has(row.label) ? 'changed' : ''}`}
                data-testid={`flag-${row.label}`}
                title={`${row.name} — ${row.hint}`}
              >
                <span className="flag-id">{row.label}</span>
                <span className="flag-state">{active ? '1' : '0'}</span>
                <span className="flag-name">{row.name}</span>
              </div>
            );
          })}
        </div>
        {!flags ? <p className="muted small">Assemble a program to read the flag register.</p> : null}
      </div>
    </section>
  );
}
