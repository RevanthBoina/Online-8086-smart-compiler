import type { Registers } from '../engine';
import { hex } from '../format';
import { ValueInspector } from './ValueInspector';

type Props = {
  registers: Registers | null;
  changed: Set<string>;
  ip: number;
  ipChanged: boolean;
};

type Row = { label: string; key: keyof Registers; bits: 16 | 8 };

const WORD_ROWS: Array<{ parent: Row; high: Row; low: Row }> = [
  { parent: { label: 'AX', key: 'ax', bits: 16 }, high: { label: 'AH', key: 'ah', bits: 8 }, low: { label: 'AL', key: 'al', bits: 8 } },
  { parent: { label: 'BX', key: 'bx', bits: 16 }, high: { label: 'BH', key: 'bh', bits: 8 }, low: { label: 'BL', key: 'bl', bits: 8 } },
  { parent: { label: 'CX', key: 'cx', bits: 16 }, high: { label: 'CH', key: 'ch', bits: 8 }, low: { label: 'CL', key: 'cl', bits: 8 } },
  { parent: { label: 'DX', key: 'dx', bits: 16 }, high: { label: 'DH', key: 'dh', bits: 8 }, low: { label: 'DL', key: 'dl', bits: 8 } },
];

const SIMPLE_ROWS: Row[] = [
  { label: 'SI', key: 'si', bits: 16 },
  { label: 'DI', key: 'di', bits: 16 },
  { label: 'BP', key: 'bp', bits: 16 },
  { label: 'SP', key: 'sp', bits: 16 },
];

const SEGMENT_ROWS: Row[] = [
  { label: 'CS', key: 'cs', bits: 16 },
  { label: 'DS', key: 'ds', bits: 16 },
  { label: 'ES', key: 'es', bits: 16 },
  { label: 'SS', key: 'ss', bits: 16 },
];

/** How a byte register highlights when its parent word changed. */
function parentOf(key: string): string | null {
  const map: Record<string, string> = { ah: 'AX', al: 'AX', bh: 'BX', bl: 'BX', ch: 'CX', cl: 'CX', dh: 'DX', dl: 'DX' };
  return map[key] ?? null;
}

function Cell({ row, registers, changed }: { row: Row; registers: Registers | null; changed: Set<string> }) {
  const value = registers ? registers[row.key] : 0;
  const digits = row.bits === 16 ? 4 : 2;
  const parent = parentOf(row.key);
  const dirty = changed.has(row.label) || (parent !== null && changed.has(parent));
  return (
    <div className={`reg-cell ${row.bits === 8 ? 'byte' : ''} ${dirty ? 'changed' : ''}`} data-testid={`reg-${row.label}`}>
      <span className="reg-name">{row.label}</span>
      <span className="reg-hex"><ValueInspector value={value} width={row.bits} label={row.label} address={['CS', 'DS', 'ES', 'SS', 'SP', 'BP', 'SI', 'DI'].includes(row.label)}>{hex(value, digits)}</ValueInspector></span>
      <span className="reg-dec">{value}</span>
    </div>
  );
}

/** Live register file read from the Rust engine. */
export function RegisterPanel({ registers, changed, ip, ipChanged }: Props) {
  return (
    <section className="panel register-panel" aria-label="CPU registers">
      <div className="panel-heading">
        <strong>Registers</strong>
        <span className="tag">hex · dec</span>
      </div>
      <div className="panel-body">
        <div className="reg-grid">
          {WORD_ROWS.map(row => (
            <div className="reg-group" key={row.parent.label}>
              <Cell row={row.parent} registers={registers} changed={changed} />
              <div className="reg-bytes">
                <Cell row={row.high} registers={registers} changed={changed} />
                <Cell row={row.low} registers={registers} changed={changed} />
              </div>
            </div>
          ))}
        </div>

        <p className="group-label">Index &amp; pointer</p>
        <div className="reg-grid">
          {SIMPLE_ROWS.map(row => (
            <Cell key={row.label} row={row} registers={registers} changed={changed} />
          ))}
        </div>

        <p className="group-label">Segments</p>
        <div className="reg-grid">
          {SEGMENT_ROWS.map(row => (
            <Cell key={row.label} row={row} registers={registers} changed={changed} />
          ))}
        </div>

        <p className="group-label">Instruction pointer</p>
        <div className={`reg-cell ip ${ipChanged ? 'changed' : ''}`} data-testid="reg-IP">
          <span className="reg-name">IP</span>
          <span className="reg-hex"><ValueInspector value={ip} width={16} label="IP" address>{hex(ip)}</ValueInspector></span>
          <span className="reg-dec">{ip}</span>
        </div>
      </div>
    </section>
  );
}
