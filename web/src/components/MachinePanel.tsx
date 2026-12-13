import type { MachineImage } from '../engine';
import { hex, hexByte, hexBytes } from '../format';
import { ValueInspector } from './ValueInspector';

type Props = {
  image: MachineImage | null;
  stale: boolean;
  error: string | null;
  onRefresh: () => void;
  onSelect: (line: number, column: number) => void;
};
const word = (value: number) => hex(value, 4);

export function MachinePanel({ image, stale, error, onRefresh, onSelect }: Props) {
  const download = () => {
    if (!image || stale) return;
    const url = URL.createObjectURL(
      new Blob([image.bytes as BlobPart], { type: 'application/octet-stream' }),
    );
    const link = document.createElement('a');
    link.href = url;
    link.download = 'program.bin';
    link.click();
    setTimeout(() => URL.revokeObjectURL(url), 0);
  };
  return (
    <section className="panel" aria-label="Machine code inspector">
      <div className="panel-heading">
        <div className="panel-title">
          <strong>Machine code</strong>
          {stale ? (
            <span className="tag">stale</span>
          ) : image ? (
            <span className="tag">{image.bytes.length} B</span>
          ) : null}
        </div>
        <div className="strip-actions">
          <button className="btn tiny" onClick={onRefresh}>
            Refresh
          </button>
          <button className="btn tiny" disabled={!image || stale} onClick={download}>
            Download .bin
          </button>
        </div>
      </div>
      {error && (
        <p role="alert" className="build-summary bad">
          <span className="build-dot" aria-hidden="true" />
          <strong>{error}</strong>
        </p>
      )}
      {stale && (
        <p className="muted small">Source changed. Refresh to inspect or download current bytes.</p>
      )}
      {!image && !error && (
        <p className="panel-body muted small">Refresh to encode the current source.</p>
      )}
      {image && (
        <div className="panel-body machine-code">
          <dl className="machine-summary">
            <div className="machine-fact">
              <dt>Origin</dt>
              <dd>{word(image.origin)}h</dd>
            </div>
            <div className="machine-fact">
              <dt>Entry</dt>
              <dd>{word(image.entry)}h</dd>
            </div>
            <div className="machine-fact">
              <dt>Code</dt>
              <dd>{image.codeSize} B</dd>
            </div>
            <div className="machine-fact">
              <dt>Data</dt>
              <dd>{image.dataSize} B</dd>
            </div>
          </dl>
          <p className="mono machine-image machine" aria-label="Encoded program bytes">
            {hexBytes(image.bytes)}
          </p>
          <div className="machine-list">
            {image.instructions.map((instruction) => (
              <div className="machine-row" key={instruction.address}>
                <button
                  type="button"
                  className="btn tiny"
                  disabled={stale}
                  onClick={() => onSelect(instruction.line, instruction.column)}
                >
                  L{instruction.line}
                </button>
                <span className="mono">
                  {word(instruction.address)} {instruction.mnemonic} {hexBytes(instruction.bytes)}
                </span>
                <ValueInspector label="Opcode" value={instruction.opcode} width={8}>
                  {hexByte(instruction.opcode)}
                </ValueInspector>
                {instruction.modrmOffset !== null && (
                  <ValueInspector
                    label="ModR/M"
                    value={instruction.bytes[instruction.modrmOffset]}
                    width={8}
                  >
                    ModR/M
                  </ValueInspector>
                )}
                {instruction.fields.map((field, index) => (
                  <ValueInspector
                    key={index}
                    label={field.kind}
                    value={field.value}
                    width={field.width}
                    address={field.kind === 'address'}
                  >
                    {field.kind}
                  </ValueInspector>
                ))}
              </div>
            ))}
          </div>
        </div>
      )}
    </section>
  );
}
