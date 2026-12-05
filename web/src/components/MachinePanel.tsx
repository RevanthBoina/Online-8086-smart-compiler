import type { MachineImage } from '../engine';
import { ValueInspector } from './ValueInspector';

type Props = { image: MachineImage | null; stale: boolean; error: string | null; onRefresh: () => void; onSelect: (line: number, column: number) => void };
const hex = (bytes: Uint8Array) => Array.from(bytes, byte => byte.toString(16).toUpperCase().padStart(2, '0')).join(' ');

export function MachinePanel({ image, stale, error, onRefresh, onSelect }: Props) {
  const download = () => {
    if (!image || stale) return;
    const url = URL.createObjectURL(new Blob([image.bytes as BlobPart], { type: 'application/octet-stream' }));
    const link = document.createElement('a'); link.href = url; link.download = 'program.bin'; link.click();
    setTimeout(() => URL.revokeObjectURL(url), 0);
  };
  return <section className="panel" aria-label="Machine code inspector">
    <div className="panel-heading"><strong>Machine code</strong><button className="btn tiny" onClick={onRefresh}>Refresh</button><button className="btn tiny" disabled={!image || stale} onClick={download}>Download .bin</button></div>
    {error && <p role="alert">{error}</p>}
    {stale && <p className="muted">Source changed. Refresh to inspect or download current bytes.</p>}
    {!image && !error && <p className="panel-body muted">Refresh to encode the current source.</p>}
    {image && <div className="panel-body machine-code">
      <p>Origin {image.origin.toString(16).toUpperCase()} · entry {image.entry.toString(16).toUpperCase()} · {image.codeSize} code bytes · {image.dataSize} data bytes · {image.bytes.length} total bytes</p>
      <p className="mono machine-image">{hex(image.bytes)}</p>
      {image.instructions.map(instruction => <div className="machine-row" key={instruction.address}>
        <button type="button" className="btn tiny" disabled={stale} onClick={() => onSelect(instruction.line, instruction.column)}>L{instruction.line}</button>
        <span className="mono">{instruction.address.toString(16).toUpperCase().padStart(4, '0')} {instruction.mnemonic} {hex(instruction.bytes)}</span>
        <ValueInspector label="Opcode" value={instruction.opcode} width={8}>{instruction.opcode.toString(16).toUpperCase().padStart(2, '0')}</ValueInspector>
        {instruction.modrmOffset !== null && <ValueInspector label="ModR/M" value={instruction.bytes[instruction.modrmOffset]} width={8}>ModR/M</ValueInspector>}
        {instruction.fields.map((field, index) => <ValueInspector key={index} label={field.kind} value={field.value} width={field.width} address={field.kind === 'address'}>{field.kind}</ValueInspector>)}
      </div>)}
    </div>}
  </section>;
}
