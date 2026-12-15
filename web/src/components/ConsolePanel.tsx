import { useEffect, useRef, useState, type FormEvent } from 'react';
import type { PendingInput } from '../engine';
import { hex } from '../format';

type Props = {
  output: string;
  pendingInput: PendingInput | null;
  waitingForInput: boolean;
  canSubmit: boolean;
  onSubmitInput: (value: string) => void;
};

function describeRequest(input: PendingInput): string {
  switch (input.kind) {
    case 'char-echo':
      return 'INT 21h / AH=01h — Enter 1 character (echoed to output; blank sends CR 0Dh).';
    case 'char-no-echo':
      return 'INT 21h / AH=08h — Enter 1 character (not echoed; blank sends CR 0Dh).';
    case 'buffered-line': {
      const address =
        input.bufferSegment !== null && input.bufferOffset !== null
          ? ` at DS:DX ${hex(input.bufferSegment)}:${hex(input.bufferOffset)}`
          : '';
      return `INT 21h / AH=0Ah — Enter up to ${input.maxLength} character${input.maxLength === 1 ? '' : 's'}${address}.`;
    }
  }
}

function decodeInitialBytes(bytes: number[]): string {
  return bytes.map(byte => String.fromCharCode(byte & 0xff)).join('');
}

/** Interactive DOS console backed strictly by Rust INT 21h execution state. */
export function ConsolePanel({ output, pendingInput, waitingForInput, canSubmit, onSubmitInput }: Props) {
  const [value, setValue] = useState('');
  const inputRef = useRef<HTMLInputElement>(null);
  const initialText =
    pendingInput?.kind === 'buffered-line' ? decodeInitialBytes(pendingInput.initialBytes) : '';

  useEffect(() => {
    if (waitingForInput && pendingInput) {
      setValue(initialText);
      inputRef.current?.focus();
    } else {
      setValue('');
    }
  }, [
    waitingForInput,
    pendingInput?.kind,
    pendingInput?.instructionAddress,
    pendingInput?.bufferSegment,
    pendingInput?.bufferOffset,
    pendingInput?.maxLength,
    initialText,
  ]);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!pendingInput || !canSubmit) return;
    const payload =
      pendingInput.kind === 'buffered-line'
        ? value
        : value.length > 0
          ? value[0]
          : '\r';
    setValue('');
    onSubmitInput(payload);
  };

  const renderedOutput = output ? output.replace(/\r\n|\r/g, '\n') : 'No output yet.';

  return (
    <section className="panel output-panel" aria-label="Program output">
      <div className="panel-heading">
        <div className="panel-title">
          <strong>Output</strong>
          <span className="tag">DOS</span>
        </div>
        <span className="panel-meta">{output ? `${output.length} chars` : 'empty'}</span>
      </div>
      <pre className="output" data-testid="console-output">{renderedOutput}</pre>
      {waitingForInput && pendingInput ? (
        <form className="console-input-box" onSubmit={submit} data-testid="console-input-prompt">
          <label className="small" htmlFor="dos-console-input">
            {describeRequest(pendingInput)}
          </label>
          <div className="console-input-row">
            <input
              ref={inputRef}
              id="dos-console-input"
              type="text"
              data-testid="console-input"
              value={value}
              maxLength={pendingInput.kind === 'buffered-line' ? pendingInput.maxLength : 1}
              onChange={event => setValue(event.target.value)}
              placeholder={pendingInput.kind === 'buffered-line' ? 'Type line and press Enter…' : 'Key (or Enter for CR)'}
              autoComplete="off"
              disabled={!canSubmit}
            />
            <button type="submit" className="btn primary tiny" data-testid="console-submit" disabled={!canSubmit}>
              Send
            </button>
          </div>
          {!pendingInput.echo ? <span className="muted small">Silent input: character will not be echoed.</span> : null}
        </form>
      ) : null}
    </section>
  );
}
