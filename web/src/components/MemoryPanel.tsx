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
  hasSession: boolean;
};

const ROW_BYTES = 16;

/** A bounded window of physical memory, rendered like a hex dump. */
export function MemoryPanel({
  memory,
  memoryAddress,
  changed,
  onNavigate,
  onPage,
  hasSession,
}: Props) {
  const [input, setInput] = useState(hexAddress(memoryAddress));

  useEffect(() => {
    setInput(hexAddress(memoryAddress));
  }, [memoryAddress]);

  const changedSet = new Set(changed);
  const rows: Array<{ address: number; bytes: number[] }> = [];
  for (let offset = 0; offset < memory.bytes.length; offset += ROW_BYTES) {
    rows.push({
      address: memory.address + offset,
      bytes: memory.bytes.slice(offset, offset + ROW_BYTES),
    });
  }

  const submit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const parsed = Number.parseInt(input.trim().replace(/^0x/i, ''), 16);
    if (Number.isFinite(parsed)) onNavigate(Math.max(0, Math.min(parsed, 0x0f_ffff)));
  };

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
        <form onSubmit={submit} className="memory-nav">
          <label htmlFor="memory-address">Address</label>
          <input
            id="memory-address"
            value={input}
            onChange={(event) => setInput(event.target.value)}
            spellCheck={false}
            aria-label="Memory address in hexadecimal"
          />
          <button type="submit" className="btn tiny">
            Go
          </button>
        </form>
        <div className="memory-pager">
          <button
            type="button"
            className="btn tiny"
            onClick={() => onPage(-1)}
            disabled={memory.address === 0}
          >
            ← Prev
          </button>
          <span className="mono muted">
            {hexAddress(memory.address)}–
            {hexAddress(memory.address + Math.max(0, memory.length - 1))}
          </span>
          <button
            type="button"
            className="btn tiny"
            onClick={() => onPage(1)}
            disabled={memory.address + memory.length >= memory.memorySize}
          >
            Next →
          </button>
        </div>
      </div>

      <div className="memory-dump" role="table" aria-label="Memory bytes">
        <div className="memory-row head" role="row">
          <span className="mem-address" role="columnheader">
            ADDR
          </span>
          <span className="mem-bytes">
            {Array.from({ length: ROW_BYTES }, (_, index) => (
              <span key={index} className="mem-byte head-cell" aria-hidden="true">
                {hex(index, 2)}
              </span>
            ))}
          </span>
          <span className="mem-ascii" role="columnheader">
            ASCII
          </span>
        </div>
        {rows.map((row) => (
          <div
            className={`memory-row ${row.address === memoryAddress ? 'current' : ''}`}
            role="row"
            key={row.address}
          >
            <span
              className="mem-address"
              role="rowheader"
              aria-label={`Address ${hexAddress(row.address)}`}
            >
              {hexAddress(row.address)}
            </span>
            <span className="mem-bytes">
              {row.bytes.map((byte, index) => {
                const address = row.address + index;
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
                      wordValue={
                        address + 1 < memory.address + memory.bytes.length
                          ? byte + memory.bytes[address + 1 - memory.address] * 256
                          : undefined
                      }
                    >
                      {hexByte(byte)}
                    </ValueInspector>
                  </span>
                );
              })}
            </span>
            <span className="mem-ascii" aria-hidden="true">
              {bytesToAscii(row.bytes)}
            </span>
          </div>
        ))}
      </div>
      <p className="memory-foot">
        {hasSession
          ? `${memory.length} of ${memory.memorySize.toLocaleString()} bytes · highlighted bytes changed in the last step`
          : 'Assemble a program to inspect memory.'}
      </p>
    </section>
  );
}
