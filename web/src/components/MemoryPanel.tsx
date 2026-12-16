import { useEffect, useState, type FormEvent } from 'react';
import type { MemoryWindow } from '../engine';
import { bytesToAscii, hex, hexAddress, hexByte } from '../format';
import { ValueInspector } from './ValueInspector';

type Props = {
  memory: MemoryWindow;
  memoryAddress: number;
  changed: number[];
  onNavigate: (address: number) => void;
  onPage: (direction: 1 | -1) => void;
  readByte?: (address: number) => number | null;
  hasSession: boolean;
};

const ROW_BYTES = 16;
const MAX_PHYSICAL_ADDRESS = 0x0f_ffff;
const HEX_ADDRESS_RE = /^(?:0x)?([0-9a-fA-F]+)$/;

/** Parse a complete physical hexadecimal address without partial parseInt acceptance. */
function parsePhysicalAddress(raw: string): { address: number } | { error: string } {
  const trimmed = raw.trim();
  const match = HEX_ADDRESS_RE.exec(trimmed);
  if (!match) {
    return { error: 'Enter a valid hexadecimal address (00000–FFFFF).' };
  }
  const value = Number.parseInt(match[1], 16);
  if (!Number.isSafeInteger(value) || value < 0 || value > MAX_PHYSICAL_ADDRESS) {
    return { error: 'Address out of range. Valid 8086 physical range is 00000–FFFFF.' };
  }
  return { address: value };
}

/** A bounded window of physical memory, rendered like a hex dump. */
export function MemoryPanel({
  memory,
  memoryAddress,
  changed,
  onNavigate,
  onPage,
  readByte,
  hasSession,
}: Props) {
  const [input, setInput] = useState(hexAddress(memoryAddress));
  const [inputError, setInputError] = useState<string | null>(null);

  useEffect(() => {
    setInput(hexAddress(memoryAddress));
    setInputError(null);
  }, [memoryAddress]);

  const changedSet = new Set(changed);
  const rows: Array<{ address: number; bytes: number[] }> = [];
  for (let offset = 0; offset < memory.bytes.length; offset += ROW_BYTES) {
    rows.push({ address: memory.address + offset, bytes: memory.bytes.slice(offset, offset + ROW_BYTES) });
  }

  const submit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const result = parsePhysicalAddress(input);
    if ('error' in result) {
      setInputError(result.error);
      return;
    }
    setInputError(null);
    onNavigate(result.address);
  };

  const memorySize = memory.memorySize;
  const windowEnd = memory.address + memory.bytes.length;

  return (
    <section className="panel memory-panel" aria-label="Memory inspector">
      <div className="panel-heading">
        <div className="panel-title">
          <strong>Memory</strong>
          <span className="tag">1 MiB · physical</span>
        </div>
        <span className="panel-meta">16 B / row</span>
      </div>
      <div className="memory-toolbar">
        <form onSubmit={submit} className="memory-nav" noValidate>
          <label htmlFor="memory-address">Address</label>
          <input
            id="memory-address"
            value={input}
            onChange={event => {
              setInput(event.target.value);
              if (inputError) setInputError(null);
            }}
            spellCheck={false}
            aria-label="Memory address in hexadecimal"
            aria-invalid={Boolean(inputError)}
            aria-describedby={inputError ? 'memory-address-error' : undefined}
          />
          <button type="submit" className="btn tiny">Go</button>
        </form>
        <div className="memory-pager">
          <button type="button" className="btn tiny" onClick={() => onPage(-1)} disabled={memory.address === 0}>
            ← Prev
          </button>
          <span className="mono muted">
            {hexAddress(memory.address)}–{hexAddress(memory.address + Math.max(0, memory.length - 1))}
          </span>
          <button type="button" className="btn tiny" onClick={() => onPage(1)} disabled={memory.address + memory.length >= memorySize}>
            Next →
          </button>
        </div>
      </div>
      {inputError && (
        <p id="memory-address-error" className="memory-error" role="alert" data-testid="memory-address-error">
          {inputError}
        </p>
      )}

      <div className="memory-dump" role="table" aria-label="Memory bytes">
        <div className="memory-row head" role="row">
          <span className="mem-address" role="columnheader">ADDR</span>
          <span className="mem-bytes">
            {Array.from({ length: ROW_BYTES }, (_, index) => (
              <span key={index} className="mem-byte head-cell" aria-hidden="true">
                {hex(index, 2)}
              </span>
            ))}
          </span>
          <span className="mem-ascii" role="columnheader">ASCII</span>
        </div>
        {rows.map(row => (
          <div className={`memory-row ${row.address === memoryAddress ? 'current' : ''}`} role="row" key={row.address}>
            <span className="mem-address" role="rowheader" aria-label={`Address ${hexAddress(row.address)}`}>
              {hexAddress(row.address)}
            </span>
            <span className="mem-bytes">
              {row.bytes.map((byte, index) => {
                const address = row.address + index;
                const nextAddress = (address + 1) % memorySize;
                const wraps = nextAddress < address;
                const nextInWindow = nextAddress >= memory.address && nextAddress < windowEnd;
                const wordValue = nextInWindow
                  ? byte + memory.bytes[nextAddress - memory.address] * 256
                  : undefined;
                const resolveWordValue = !nextInWindow && readByte
                  ? () => {
                    const high = readByte(nextAddress);
                    return high === null ? undefined : byte + high * 256;
                  }
                  : undefined;
                const wordNote = wraps
                  ? `High byte wraps to physical address ${hexAddress(nextAddress)} (20-bit 8086 addressing).`
                  : undefined;

                return (
                  <span
                    key={address}
                    className={`mem-byte ${changedSet.has(address) ? 'changed' : ''} ${byte === 0 ? 'zero' : ''}`}
                    data-testid={`mem-${hexAddress(address)}`}
                    role="cell"
                  >
                    <ValueInspector
                      label={`Memory ${hexAddress(address)}`}
                      value={byte}
                      width={8}
                      wordValue={wordValue}
                      resolveWordValue={resolveWordValue}
                      wordNote={wordNote}
                    >
                      {hexByte(byte)}
                    </ValueInspector>
                  </span>
                );
              })}
            </span>
            <span className="mem-ascii" aria-hidden="true">{bytesToAscii(row.bytes)}</span>
          </div>
        ))}
      </div>
      <p className="memory-foot">
        {hasSession
          ? `${memory.length} of ${memorySize.toLocaleString()} bytes · 20-bit physical range 00000–FFFFF · highlighted bytes changed in the last step`
          : 'Assemble a program to inspect memory.'}
      </p>
    </section>
  );
}
