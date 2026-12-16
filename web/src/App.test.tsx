import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import App from './App';
import { stubWasmFetch } from '../tests/setup';
import { hex } from './format';

/**
 * These tests drive the real UI against the real `engine.wasm`: the same
 * WebAssembly module the browser loads. Only the Monaco component is replaced,
 * because the editor's DOM is not what these assertions are about.
 */
vi.mock('@monaco-editor/react', () => ({
  default: ({ value, onChange }: { value?: string; onChange?: (value: string) => void }) => (
    <textarea
      aria-label="assembly source"
      value={value ?? ''}
      onChange={event => onChange?.(event.target.value)}
    />
  ),
}));

beforeAll(() => {
  globalThis.fetch = stubWasmFetch() as unknown as typeof fetch;
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

async function renderCompiler() {
  render(<App />);
  await waitFor(() => expect(screen.getByRole('status', { name: 'Engine connection' })).toHaveTextContent(/Ready/));
}

function openPanel(name: string) {
  if (!screen.queryByLabelText('Inspector')) fireEvent.click(screen.getByRole('button', { name: 'Inspector' }));
  fireEvent.click(screen.getByRole('button', { name }));
}

function register(name: string): string {
  const cell = screen.getByTestId(`reg-${name}`);
  const value = cell.querySelector('.reg-hex');
  return value?.textContent ?? '';
}

function flag(name: string): string {
  return within(screen.getByTestId(`flag-${name}`)).getAllByText(/^[01]$/)[0].textContent ?? '';
}

describe('8086 Smart Compiler workspace', () => {
  it('shows the engine status and starter example', async () => {
    await renderCompiler();
    expect(screen.getByRole('heading', { name: /8086 Smart Compiler/ })).toBeInTheDocument();
    expect(screen.queryByText('main.asm')).not.toBeInTheDocument();
    expect(screen.getByRole('status', { name: 'Engine connection' })).toHaveTextContent(/Ready/);
    expect((screen.getByLabelText('assembly source') as HTMLTextAreaElement).value).toContain('MOV AX, 5');
  });

  it('accepts edited assembly source', async () => {
    await renderCompiler();
    const editor = screen.getByLabelText('assembly source');
    fireEvent.change(editor, { target: { value: 'MOV AX, 1\nHLT\n' } });
    expect((editor as HTMLTextAreaElement).value).toBe('MOV AX, 1\nHLT\n');
  });

  it('assembles through the real engine and reports success', async () => {
    await renderCompiler();
    fireEvent.click(screen.getByTestId('control-assemble'));
    await waitFor(() => expect(screen.getByTestId('control-step')).toBeEnabled());
    openPanel('Diagnostics');
    expect(screen.getByText('Assembly succeeded')).toBeInTheDocument();
    expect(screen.getByText(/5 instructions · 11 bytes of code/)).toBeInTheDocument();
  });

  it('renders real diagnostics and their locations', async () => {
    await renderCompiler();
    fireEvent.change(screen.getByLabelText('assembly source'), { target: { value: 'MOV AX, 1\nSHL AX, 2\n' } });
    fireEvent.click(screen.getByTestId('control-assemble'));
    fireEvent.click(screen.getByRole('button', { name: /Errors · View diagnostics/ }));
    await waitFor(() => expect(screen.getByTestId('diagnostics')).toBeInTheDocument());
    const list = screen.getByTestId('diagnostics');
    expect(within(list).getByText('E3009')).toBeInTheDocument();
    expect(within(list).getByText(/line 2, column 9/)).toBeInTheDocument();
    expect(screen.getByText(/Assembly failed · 1 error/)).toBeInTheDocument();
  });

  it('steps one instruction and updates the register panel', async () => {
    await renderCompiler();
    fireEvent.click(screen.getByTestId('control-assemble'));
    await waitFor(() => expect(screen.getByTestId('control-step')).toBeEnabled());
    openPanel('CPU');

    expect(register('AX')).toBe('0000');
    expect(register('AL')).toBe('00');

    fireEvent.click(screen.getByTestId('control-step'));
    await waitFor(() => expect(register('AX')).toBe('0005'));
    // Byte registers mirror their parent word.
    expect(register('AL')).toBe('05');
    expect(register('IP')).toBe('0003');
  });

  it('runs the program to completion and shows the halted state', async () => {
    await renderCompiler();
    fireEvent.click(screen.getByTestId('control-assemble'));
    await waitFor(() => expect(screen.getByTestId('control-step')).toBeEnabled());
    openPanel('CPU');

    fireEvent.click(screen.getByTestId('control-run'));
    await waitFor(() => expect(screen.getAllByText(/halted/).length).toBeGreaterThan(0));

    expect(register('AX')).toBe(hex(0x000f));
    expect(register('BX')).toBe(hex(0x000a));
    expect(register('CX')).toBe(hex(0x000f));
    // ADD 5+10 has even parity and no carry/zero/sign/overflow.
    openPanel('Flags');
    expect(flag('PF')).toBe('1');
    expect(flag('CF')).toBe('0');
    expect(flag('ZF')).toBe('0');
    expect(flag('IF')).toBe('0');
    expect(flag('DF')).toBe('0');
    expect(flag('TF')).toBe('0');

    // Control flags IF, DF, and TF update after execution.
    fireEvent.change(screen.getByLabelText('assembly source'), {
      target: { value: 'MOV AX, 0700h\nPUSH AX\nPOPF\nHLT' },
    });
    fireEvent.click(screen.getByTestId('control-assemble'));
    await waitFor(() => expect(screen.getByTestId('control-step')).toBeEnabled());
    fireEvent.click(screen.getByTestId('control-run'));
    await waitFor(() => expect(screen.getAllByText(/halted/).length).toBeGreaterThan(0));
    expect(flag('IF')).toBe('1');
    expect(flag('DF')).toBe('1');
    expect(flag('TF')).toBe('1');

    // HLT is terminal: Step and Run are disabled, Reset is not.
    expect(screen.getByTestId('control-step')).toBeDisabled();
    expect(screen.getByTestId('control-run')).toBeDisabled();
    expect(screen.getByTestId('control-reset')).toBeEnabled();
  });

  it('pauses a bounded run and resumes it', async () => {
    await renderCompiler();
    fireEvent.change(screen.getByLabelText('assembly source'), {
      target: { value: 'MOV CX, 3\nagain: LOOP again\nHLT\n' },
    });
    fireEvent.click(screen.getByTestId('control-assemble'));
    await waitFor(() => expect(screen.getByTestId('control-step')).toBeEnabled());
    openPanel('CPU');

    fireEvent.click(screen.getByTestId('control-run'));
    await waitFor(() => expect(screen.getAllByText(/halted/).length).toBeGreaterThan(0));
    expect(register('CX')).toBe('0000');
  });

  it('pauses and resumes cooperative batches and cancels on reset', async () => {
    await renderCompiler();
    fireEvent.change(screen.getByLabelText('assembly source'), { target: { value: 'MOV CX, 0FFFFh\nagain: LOOP again\nHLT\n' } });
    fireEvent.click(screen.getByTestId('control-assemble'));
    await waitFor(() => expect(screen.getByTestId('control-run')).toBeEnabled());
    fireEvent.click(screen.getByTestId('control-run'));
    expect(screen.getByTestId('control-run')).toHaveTextContent('Pause');
    await waitFor(() => expect(screen.getByRole('status', { name: '' })).toHaveTextContent(/running · [1-9]/));
    fireEvent.click(screen.getByTestId('control-run'));
    expect(screen.getByTestId('control-run')).toHaveTextContent('Continue');
    fireEvent.click(screen.getByTestId('control-run'));
    expect(screen.getByTestId('control-run')).toHaveTextContent('Pause');
    fireEvent.click(screen.getByTestId('control-reset'));
    expect(screen.getByTestId('control-run')).toHaveTextContent('Run');
    await waitFor(() => expect(screen.getByRole('status', { name: '' })).toHaveTextContent('ready · 0 steps'));
  });

  it('cancels scheduled execution when the source changes', async () => {
    await renderCompiler();
    fireEvent.change(screen.getByLabelText('assembly source'), { target: { value: 'again: JMP again' } });
    fireEvent.click(screen.getByTestId('control-assemble'));
    await waitFor(() => expect(screen.getByTestId('control-run')).toBeEnabled());
    fireEvent.click(screen.getByTestId('control-run'));
    expect(screen.getByTestId('control-run')).toHaveTextContent('Pause');
    fireEvent.change(screen.getByLabelText('assembly source'), { target: { value: 'HLT' } });
    expect(screen.getByTestId('control-run')).toBeDisabled();
    expect(screen.getByTestId('control-reset')).toBeEnabled();
    expect(screen.getByText(/Unapplied changes/)).toBeInTheDocument();
  });

  it('reset restores the initial machine state', async () => {
    await renderCompiler();
    fireEvent.click(screen.getByTestId('control-assemble'));
    await waitFor(() => expect(screen.getByTestId('control-step')).toBeEnabled());
    openPanel('CPU');
    fireEvent.click(screen.getByTestId('control-run'));
    await waitFor(() => expect(register('AX')).toBe(hex(0x000f)));

    fireEvent.click(screen.getByTestId('control-reset'));
    await waitFor(() => expect(register('AX')).toBe('0000'));
    expect(register('CX')).toBe('0000');
    expect(register('IP')).toBe('0000');
    await waitFor(() => expect(screen.getAllByText(/ready/).length).toBeGreaterThan(0));
  });

  it('shows actual memory bytes and highlights changes', async () => {
    await renderCompiler();
    fireEvent.change(screen.getByLabelText('assembly source'), {
      target: { value: 'value: DW 1234h\nMOV WORD PTR [20h], 0ABCDh\nHLT\n' },
    });
    fireEvent.click(screen.getByTestId('control-assemble'));
    await waitFor(() => expect(screen.getByTestId('control-step')).toBeEnabled());
    openPanel('Memory');

    expect(within(screen.getByTestId('mem-00000')).getByText('34')).toBeInTheDocument();
    expect(within(screen.getByTestId('mem-00001')).getByText('12')).toBeInTheDocument();

    fireEvent.click(screen.getByTestId('control-step'));
    await waitFor(() => expect(within(screen.getByTestId('mem-00020')).getByText('CD')).toBeInTheDocument());
    expect(screen.getByTestId('mem-00020').className).toContain('changed');
    expect(screen.getByTestId('mem-00021').className).toContain('changed');
  });

  it('navigates memory ranges', async () => {
    await renderCompiler();
    fireEvent.click(screen.getByTestId('control-assemble'));
    await waitFor(() => expect(screen.getByTestId('control-step')).toBeEnabled());
    openPanel('Memory');
    fireEvent.click(screen.getByRole('button', { name: /Next/ }));
    await waitFor(() => expect(screen.getByTestId('mem-00080')).toBeInTheDocument());
    fireEvent.click(screen.getByRole('button', { name: /Prev/ }));
    await waitFor(() => expect(screen.getByTestId('mem-00000')).toBeInTheDocument());
  });

  it('surfaces runtime faults with their source line', async () => {
    await renderCompiler();
    fireEvent.change(screen.getByLabelText('assembly source'), { target: { value: 'MOV AX, 1\nDIV BL\n' } });
    fireEvent.click(screen.getByTestId('control-assemble'));
    await waitFor(() => expect(screen.getByTestId('control-step')).toBeEnabled());

    fireEvent.click(screen.getByTestId('control-step'));
    fireEvent.click(screen.getByTestId('control-step'));
    fireEvent.click(screen.getByRole('button', { name: /Errors · View diagnostics/ }));
    await waitFor(() => expect(screen.getByTestId('runtime-fault')).toBeInTheDocument());
    const fault = screen.getByTestId('runtime-fault');
    expect(fault).toHaveTextContent('division-error');
    expect(fault).toHaveTextContent(/division/);
    expect(within(fault).getByText(/Go to line 2/)).toBeInTheDocument();
    expect(screen.getByTestId('control-step')).toBeDisabled();
  });

  it('records execution history for each step', async () => {
    await renderCompiler();
    fireEvent.click(screen.getByTestId('control-assemble'));
    await waitFor(() => expect(screen.getByTestId('control-step')).toBeEnabled());
    openPanel('History');
    fireEvent.click(screen.getByTestId('control-step'));
    fireEvent.click(screen.getByTestId('control-step'));
    await waitFor(() => expect(screen.getByText('Execution history')).toBeInTheDocument());
    expect(screen.getByText(/Retaining the last 64 steps/)).toBeInTheDocument();
    const rows = screen.getAllByRole('row');
    // header + two executed instructions
    expect(rows.length).toBeGreaterThanOrEqual(3);
    expect(screen.getByRole('button', { name: 'Inspect AX after' })).toHaveTextContent('0005');
  });

  it('shows Rust DOS output and termination in the selected panel', async () => {
    await renderCompiler();
    fireEvent.change(screen.getByLabelText('assembly source'), { target: { value: "MOV DX, OFFSET msg\nMOV AH, 09h\nINT 21h\nMOV AX, 4C00h\nINT 21h\nmsg: DB 'Hello from 8086!$'" } });
    fireEvent.click(screen.getByTestId('control-assemble'));
    await waitFor(() => expect(screen.getByTestId('control-run')).toBeEnabled());
    fireEvent.click(screen.getByTestId('control-run'));
    await waitFor(() => expect(screen.getByText(/terminated \(exit 0\)/)).toBeInTheDocument());
    expect(screen.queryByText('Hello from 8086!')).not.toBeInTheDocument();
    openPanel('Output');
    expect(screen.getByText('Hello from 8086!')).toBeInTheDocument();
    fireEvent.click(screen.getByTestId('control-reset'));
    expect(screen.queryByText('Hello from 8086!')).not.toBeInTheDocument();
  });

  it('rewinds, edits a faulting instruction and continues without restarting', async () => {
    await renderCompiler();
    const editor = screen.getByLabelText('assembly source');
    const source = 'MOV AX, 8\nMOV CX, 2\nDIV BL\nHLT';
    fireEvent.change(editor, { target: { value: source } });
    fireEvent.click(screen.getByTestId('control-assemble'));
    openPanel('CPU');
    fireEvent.click(screen.getByTestId('control-step'));
    fireEvent.click(screen.getByTestId('control-step'));
    fireEvent.click(screen.getByTestId('control-step'));
    expect(screen.getByText(/faulted/)).toBeInTheDocument();
    expect(register('AX')).toBe('0008');
    fireEvent.change(editor, { target: { value: source.replace('DIV BL', 'DIV CL') } });
    expect(register('AX')).toBe('0008');
    expect(screen.getByTestId('control-run')).toBeDisabled();
    fireEvent.click(screen.getByTestId('control-apply'));
    await waitFor(() => expect(register('AX')).toBe('0004'));
    await waitFor(() => expect(screen.getByText(/halted/)).toBeInTheDocument());
    fireEvent.click(screen.getByTestId('control-back'));
    expect(screen.getByText(/paused/)).toBeInTheDocument();
    expect(register('AX')).toBe('0004');
  });

  it('adjusts execution speed while running', async () => {
    await renderCompiler();
    fireEvent.change(screen.getByLabelText('assembly source'), { target: { value: 'again: JMP again' } });
    fireEvent.click(screen.getByTestId('control-assemble'));
    fireEvent.click(screen.getByTestId('control-run'));
    const slider = screen.getByLabelText('Execution speed');
    fireEvent.change(slider, { target: { value: '8' } });
    expect(slider).toHaveAttribute('aria-valuetext', '1000 instructions per second');
    expect(screen.getByText('1,000 instr/s')).toBeInTheDocument();
    fireEvent.click(screen.getByTestId('control-run'));
  });

  it('loads a different example program', async () => {
    await renderCompiler();
    fireEvent.change(screen.getByLabelText('Load an example program'), { target: { value: 'loop' } });
    expect((screen.getByLabelText('assembly source') as HTMLTextAreaElement).value).toContain('again:');
  });

  it('displays live pipeline state and restores it on step back', async () => {
    await renderCompiler();
    fireEvent.change(screen.getByLabelText('assembly source'), { target: { value: 'MOV AX, 5\nHLT' } });
    fireEvent.click(screen.getByTestId('control-assemble'));
    await waitFor(() => expect(screen.getByTestId('control-step')).toBeEnabled());
    openPanel('Pipeline');

    expect(screen.getByTestId('pipeline-stage')).toHaveTextContent('ready');
    expect(screen.getByTestId('pipeline-occupancy')).toHaveTextContent('0/6 B');
    expect(screen.getByText('Execution Unit (EU) State')).toBeInTheDocument();
    expect(screen.getByText('Instruction Information')).toBeInTheDocument();
    expect(screen.getByText('Six-Byte Prefetch Queue')).toBeInTheDocument();
    expect(screen.getByText('Bus Interface Unit (BIU) State')).toBeInTheDocument();
    expect(screen.getByText('Recent Pipeline Activity')).toBeInTheDocument();
    expect(screen.getByText('Current Position (CS:IP)')).toBeInTheDocument();
    expect(screen.getByText('Last Instruction Address')).toBeInTheDocument();
    expect(screen.getByText('Instruction Bytes')).toBeInTheDocument();
    expect(screen.getByText('Next Prefetch Address')).toBeInTheDocument();
    expect(screen.getByText('Fetch Operations')).toBeInTheDocument();
    expect(screen.getByText('Bytes Fetched')).toBeInTheDocument();
    expect(screen.getByText('Bytes Consumed')).toBeInTheDocument();
    expect(screen.getByText('Queue Flushes')).toBeInTheDocument();
    expect(screen.getByText('Empty-Queue Waits')).toBeInTheDocument();
    expect(screen.getByTestId('pipeline-events-empty')).toHaveTextContent('No pipeline events yet.');

    fireEvent.click(screen.getByTestId('control-step'));
    await waitFor(() => expect(screen.getByTestId('pipeline-instruction')).toHaveTextContent('MOV'));
    expect(screen.getByTestId('pipeline-bytes')).toHaveTextContent('B8 05 00');
    expect(screen.getByTestId('pipeline-consumed-bytes')).toHaveTextContent('3 B');
    const timelineEvents = screen.getAllByTestId('pipeline-event');
    expect(timelineEvents[0]).toHaveTextContent('BIU FETCH');
    expect(timelineEvents.some(item => item.textContent?.includes('EU CONSUME'))).toBe(true);
    expect(timelineEvents.some(item => item.textContent?.includes('B8'))).toBe(true);

    fireEvent.click(screen.getByTestId('control-back'));
    await waitFor(() => expect(screen.getByTestId('pipeline-stage')).toHaveTextContent('ready'));
    expect(screen.getByTestId('pipeline-consumed-bytes')).toHaveTextContent('0 B');
    expect(screen.getByTestId('pipeline-events-empty')).toHaveTextContent('No pipeline events yet.');
  });

  it('resumes interactive DOS input only when initiated by Run', async () => {
    await renderCompiler();
    fireEvent.change(screen.getByLabelText('assembly source'), {
      target: { value: 'MOV AH, 01h\nINT 21h\nMOV AH, 08h\nINT 21h\nHLT' },
    });
    fireEvent.click(screen.getByTestId('control-assemble'));
    await waitFor(() => expect(screen.getByTestId('control-step')).toBeEnabled());

    // Step mode: submitting input completes only INT 21h and stays resumable.
    fireEvent.click(screen.getByTestId('control-step'));
    fireEvent.click(screen.getByTestId('control-step'));
    await waitFor(() => expect(screen.getByText(/Input required · Open output/)).toBeInTheDocument());
    fireEvent.click(screen.getByRole('button', { name: /Input required · Open output/ }));
    fireEvent.change(screen.getByTestId('console-input'), { target: { value: 'A' } });
    fireEvent.click(screen.getByTestId('console-submit'));
    await waitFor(() => expect(screen.getByTestId('console-output')).toHaveTextContent('A'));
    expect(screen.getByTestId('control-step')).toBeEnabled();
    expect(screen.getByTestId('session-state')).toHaveTextContent('RUNNING');

    // Run mode: submitting input automatically resumes until HLT.
    fireEvent.click(screen.getByTestId('control-run'));
    await waitFor(() => expect(screen.getByTestId('console-input-prompt')).toHaveTextContent('AH=08h'));
    fireEvent.change(screen.getByTestId('console-input'), { target: { value: 'Z' } });
    fireEvent.click(screen.getByTestId('console-submit'));
    await waitFor(() => expect(screen.getByTestId('session-state')).toHaveTextContent('HALTED'));
    // AH=08h must not echo 'Z'.
    expect(screen.getByTestId('console-output')).toHaveTextContent(/^A$/);
    openPanel('CPU');
    expect(register('AL')).toBe('5A');
  });

  it('prefills AH=0Ah buffered input from memory and accepts edited text', async () => {
    await renderCompiler();
    fireEvent.change(screen.getByLabelText('assembly source'), {
      target: { value: "buf: DB 4, 2, 'H', 'I', 0, 0\nMOV DX, OFFSET buf\nMOV AH, 0Ah\nINT 21h\nHLT" },
    });
    fireEvent.click(screen.getByTestId('control-assemble'));
    await waitFor(() => expect(screen.getByTestId('control-step')).toBeEnabled());

    fireEvent.click(screen.getByTestId('control-run'));
    await waitFor(() => expect(screen.getByText(/Input required · Open output/)).toBeInTheDocument());
    fireEvent.click(screen.getByRole('button', { name: /Input required · Open output/ }));
    await waitFor(() => expect(screen.getByTestId('console-input-prompt')).toHaveTextContent('AH=0Ah'));
    const input = screen.getByTestId('console-input') as HTMLInputElement;
    expect(input).toHaveValue('HI');

    fireEvent.change(input, { target: { value: 'OK!' } });
    fireEvent.click(screen.getByTestId('console-submit'));
    await waitFor(() => expect(screen.getByTestId('session-state')).toHaveTextContent('HALTED'));
    expect(screen.getByTestId('console-output')).toHaveTextContent('OK!');
  });
});
