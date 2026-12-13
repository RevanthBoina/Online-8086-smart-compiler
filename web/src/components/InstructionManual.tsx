import { useEffect, useRef } from 'react';

type Props = { onClose: () => void };

/** An on-demand guide to the dialect and debugger implemented by this compiler. */
export function InstructionManual({ onClose }: Props) {
  const dialog = useRef<HTMLDivElement>(null);
  const close = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    close.current?.focus();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        onClose();
        return;
      }
      if (event.key !== 'Tab') return;
      const focusable = dialog.current?.querySelectorAll<HTMLElement>(
        'button, a[href], input, select, textarea, [tabindex]:not([tabindex="-1"])',
      );
      if (!focusable?.length) return;
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    };
    document.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('keydown', onKeyDown);
      previous?.focus();
    };
  }, [onClose]);
  return (
    <div
      className="manual-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        className="manual"
        role="dialog"
        aria-modal="true"
        aria-labelledby="manual-title"
        ref={dialog}
      >
        <div className="manual-heading">
          <div>
            <span className="manual-kicker">8086 reference</span>
            <h2 id="manual-title">Instruction manual</h2>
          </div>
          <button
            ref={close}
            className="btn"
            onClick={onClose}
            aria-label="Close instruction manual"
          >
            Close
          </button>
        </div>
        <div className="manual-body" tabIndex={0} aria-label="Manual contents">
          <section>
            <h3>Getting started</h3>
            <ol>
              <li>
                Write assembly in the editor, or open <strong>Editor options</strong> to load an
                example.
              </li>
              <li>
                Select <strong>Assemble</strong> to check the source and create a fresh execution
                session. Errors and their locations appear in Diagnostics.
              </li>
              <li>
                Use <strong>Run</strong> to execute, <strong>Pause</strong> to stop temporarily, or{' '}
                <strong>Step</strong> to execute one instruction. <strong>Step Back</strong>{' '}
                restores a retained previous state; <strong>Reset</strong> restarts the current
                program.
              </li>
              <li>
                The Inspector shows registers, flags, memory, history, output and diagnostics. Open
                Machine and select Refresh to see encoded bytes or download a flat <code>.bin</code>{' '}
                file.
              </li>
              <li>
                After editing a paused or faulted program, use{' '}
                <strong>Apply Changes &amp; Continue</strong> when compatible. An incompatible edit
                or failed assembly leaves the checkpoint intact. Assembling successfully starts a
                new session.
              </li>
            </ol>
          </section>
          <section>
            <h3>Source syntax</h3>
            <p>
              Labels require a colon, for example <code>start:</code>. Comments begin with{' '}
              <code>;</code>. Instructions and registers are case-insensitive. Use decimal (
              <code>42</code>), hexadecimal (<code>2Ah</code> or <code>0x2A</code>) or binary (
              <code>1010b</code>).
            </p>
            <p>
              Use <code>DB</code> for bytes and strings, <code>DW</code> for little-endian words,
              and <code>?</code> for zero-initialized reserved storage. <code>OFFSET label</code>{' '}
              resolves a label address. Memory forms include <code>[BX+SI+4]</code>,{' '}
              <code>[BP]</code> and <code>[1234h]</code>; use <code>BYTE PTR</code> or{' '}
              <code>WORD PTR</code> when the width is ambiguous.
            </p>
            <pre>{'start: MOV AX, 5\n       ADD AX, 3\n       HLT\nvalue: DW 1234h'}</pre>
          </section>
          <section>
            <h3>Supported instructions</h3>
            <dl className="manual-list">
              <dt>Move</dt>
              <dd>
                <code>MOV</code> copies a register, memory value or immediate to a compatible
                destination. Memory-to-memory moves and loading CS are not supported.
              </dd>
              <dt>Arithmetic</dt>
              <dd>
                <code>ADD ADC SUB SBB INC DEC NEG CMP</code>; <code>CMP</code> updates flags without
                storing a result. <code>INC</code> and <code>DEC</code> preserve CF.{' '}
                <code>MUL IMUL DIV IDIV</code> use the implicit accumulator registers; invalid
                division raises a fault.
              </dd>
              <dt>Logic &amp; bits</dt>
              <dd>
                <code>AND OR XOR NOT</code>; <code>SHL</code> (alias <code>SAL</code>),{' '}
                <code>SHR SAR ROL ROR RCL RCR</code>. Shift and rotate counts are <code>1</code> or{' '}
                <code>CL</code>.
              </dd>
              <dt>Branches</dt>
              <dd>
                <code>
                  JMP JE/JZ JNE/JNZ JA/JNBE JBE/JNA JC/JB/JNAE JNC/JAE/JNB JG/JNLE JGE/JNL JL/JNGE
                  JLE/JNG JP/JPE JNP/JPO JO JNO JS JNS JCXZ
                </code>
                . Conditional branches use short displacements.
              </dd>
              <dt>Loops &amp; calls</dt>
              <dd>
                <code>LOOP LOOPE/LOOPZ LOOPNE/LOOPNZ PUSH POP CALL RET</code>. LOOP decrements CX;
                calls and stack operations use SS:SP.
              </dd>
              <dt>Control &amp; I/O</dt>
              <dd>
                <code>NOP HLT INT</code>. The interpreter supports <code>INT 21h</code> functions
                AH=02h (write DL), 09h (write a DS:DX string ending in <code>$</code>) and 4Ch (exit
                with AL). Other interrupts or functions fault.
              </dd>
            </dl>
            <p>
              Only the supported subset is assembled; unsupported 8086 instructions or forms are
              reported as diagnostics.
            </p>
          </section>
          <section>
            <h3>Registers and flags</h3>
            <dl className="manual-list">
              <dt>AX, BX, CX, DX</dt>
              <dd>
                16-bit general registers. Their high and low byte halves are AH/AL, BH/BL, CH/CL and
                DH/DL. AX is the accumulator; CX is used by loops and CL by variable shifts.
              </dd>
              <dt>SI, DI, BP, SP</dt>
              <dd>
                Index, base and stack-pointer registers. BX or BP can be combined with SI or DI in
                memory addresses. BP-based addresses default to SS; other addresses default to DS.
              </dd>
              <dt>CS, DS, ES, SS, IP</dt>
              <dd>
                Segment registers and the instruction pointer. IP points to the next instruction;
                SS:SP is the stack and CS selects the code segment. A physical address uses segment
                × 16 + offset.
              </dd>
              <dt>CF, PF, AF, ZF, SF, OF</dt>
              <dd>
                Carry/borrow, parity, auxiliary carry, zero, sign and signed overflow flags.
                Instructions affect different flags; see the Flags inspector while stepping.
              </dd>
            </dl>
          </section>
          <section>
            <h3>Keys and inspection</h3>
            <p>
              Use <kbd>Tab</kbd> / <kbd>Shift</kbd>+<kbd>Tab</kbd> to move between controls, and{' '}
              <kbd>Enter</kbd> or <kbd>Space</kbd> to activate them. <kbd>Escape</kbd> closes this
              manual or a value popup. The editor supports normal text editing, including{' '}
              <kbd>Ctrl</kbd>+<kbd>Z</kbd> (undo), or <kbd>⌘</kbd>+<kbd>Z</kbd> on macOS.
            </p>
            <p>
              Select a register, memory byte, history value or encoded field to inspect its decimal,
              hexadecimal and binary forms. For a source expression, place the editor cursor on it,
              open Editor options and choose <strong>Inspect value at cursor</strong>. Its value
              comes from the assembler. Memory-byte details can also open a little-endian word.
            </p>
          </section>
        </div>
      </div>
    </div>
  );
}
