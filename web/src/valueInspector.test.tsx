import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { MemoryPanel } from './components/MemoryPanel';
import { ValueInspector } from './components/ValueInspector';
import type { MemoryWindow } from './engine';

afterEach(cleanup);

describe('contextual value inspector', () => {
  it('shows signed and unsigned interpretations and closes with Escape', () => {
    render(<ValueInspector label="AL" value={255} width={8}>FF</ValueInspector>);
    fireEvent.click(screen.getByRole('button', { name: 'Inspect AL' }));
    expect(screen.getByText('Unsigned: 255')).toBeInTheDocument();
    expect(screen.getByText('Signed: -1')).toBeInTheDocument();
    expect(screen.getByText('Binary: 1111 1111')).toBeInTheDocument();
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('keeps physical addresses unsigned and untruncated', () => {
    render(<ValueInspector label="Address" value={0xabcde} width={20} address>address</ValueInspector>);
    fireEvent.click(screen.getByRole('button', { name: 'Inspect Address' }));
    expect(screen.getByText('Hex: ABCDE')).toBeInTheDocument();
    expect(screen.queryByText(/Signed:/)).not.toBeInTheDocument();
  });

  it('portals outside low-opacity parents, keeps nested popovers usable, and handles Escape/outside clicks', () => {
    render(
      <div data-testid="dim-parent" style={{ opacity: 0.25 }}>
        <ValueInspector label="Memory 00000" value={0} width={8} wordValue={0x1200}>
          00
        </ValueInspector>
      </div>,
    );

    const parent = screen.getByTestId('dim-parent');
    fireEvent.click(screen.getByRole('button', { name: 'Inspect Memory 00000' }));

    const byteDialog = screen.getByRole('dialog', { name: 'Memory 00000 value' });
    expect(byteDialog.parentElement).toBe(document.body);
    expect(parent).not.toContainElement(byteDialog);
    expect(within(byteDialog).getByText('Original: 0')).toBeInTheDocument();
    expect(within(byteDialog).getByText('Width: 8 bits')).toBeInTheDocument();
    expect(within(byteDialog).getByText('Unsigned: 0')).toBeInTheDocument();
    expect(within(byteDialog).getByText('Signed: 0')).toBeInTheDocument();
    expect(within(byteDialog).getByText('Binary: 0000 0000')).toBeInTheDocument();
    expect(within(byteDialog).getByText('Hex: 00')).toBeInTheDocument();
    expect(within(byteDialog).getByText('Little-endian: 00')).toBeInTheDocument();
    expect(within(byteDialog).getByRole('button', { name: 'Copy decimal' })).toBeInTheDocument();

    fireEvent.click(within(byteDialog).getByRole('button', { name: 'Inspect Little-endian word at Memory 00000' }));
    const wordDialog = screen.getByRole('dialog', { name: 'Little-endian word at Memory 00000 value' });
    expect(wordDialog.parentElement).toBe(document.body);
    expect(byteDialog).toBeInTheDocument();
    expect(within(wordDialog).getByText('Hex: 1200')).toBeInTheDocument();
    expect(within(wordDialog).getByText('Little-endian: 00 12')).toBeInTheDocument();

    // Clicking inside the portaled nested popover must not close its parent.
    fireEvent.pointerDown(within(wordDialog).getByRole('button', { name: 'Copy decimal' }));
    expect(byteDialog).toBeInTheDocument();
    expect(wordDialog).toBeInTheDocument();

    // Escape closes the nested dialog first, then the parent.
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(screen.queryByRole('dialog', { name: 'Little-endian word at Memory 00000 value' })).not.toBeInTheDocument();
    expect(screen.getByRole('dialog', { name: 'Memory 00000 value' })).toBeInTheDocument();

    fireEvent.pointerDown(document.body);
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('inspects little-endian words across a 128-byte window boundary and wraps at FFFFFh', () => {
    const firstWindow: MemoryWindow = {
      address: 0,
      length: 128,
      memorySize: 0x10_0000,
      bytes: Array.from({ length: 128 }, (_, index) => (index === 127 ? 0x34 : 0)),
    };
    const readByte = vi.fn((address: number) => (address === 0x00080 ? 0x12 : address === 0x00000 ? 0xbb : 0));
    const { rerender } = render(
      <MemoryPanel
        memory={firstWindow}
        memoryAddress={0}
        changed={[]}
        onNavigate={() => {}}
        onPage={() => {}}
        readByte={readByte}
        hasSession
      />,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Inspect Memory 0007F' }));
    expect(readByte).toHaveBeenCalledWith(0x00080);
    fireEvent.click(screen.getByRole('button', { name: 'Inspect Little-endian word at Memory 0007F' }));
    const crossWindowWord = screen.getByRole('dialog', { name: 'Little-endian word at Memory 0007F value' });
    expect(within(crossWindowWord).getByText('Hex: 1234')).toBeInTheDocument();
    expect(within(crossWindowWord).getByText('Little-endian: 34 12')).toBeInTheDocument();
    fireEvent.pointerDown(document.body);

    const endWindow: MemoryWindow = {
      address: 0x0f_ff80,
      length: 128,
      memorySize: 0x10_0000,
      bytes: Array.from({ length: 128 }, (_, index) => (index === 127 ? 0xaa : 0)),
    };
    rerender(
      <MemoryPanel
        memory={endWindow}
        memoryAddress={0x0f_ff80}
        changed={[]}
        onNavigate={() => {}}
        onPage={() => {}}
        readByte={readByte}
        hasSession
      />,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Inspect Memory FFFFF' }));
    expect(readByte).toHaveBeenCalledWith(0x00000);
    fireEvent.click(screen.getByRole('button', { name: 'Inspect Little-endian word at Memory FFFFF' }));
    const wrappedWord = screen.getByRole('dialog', { name: 'Little-endian word at Memory FFFFF value' });
    expect(within(wrappedWord).getByText('Hex: BBAA')).toBeInTheDocument();
    expect(within(wrappedWord).getByText('Little-endian: AA BB')).toBeInTheDocument();
    expect(within(wrappedWord).getByText(/wraps to physical address 00000/i)).toBeInTheDocument();
  });

  it('rejects partial or out-of-range hex addresses and accepts full valid hex input', () => {
    const onNavigate = vi.fn();
    const memory: MemoryWindow = {
      address: 0,
      length: 128,
      memorySize: 0x10_0000,
      bytes: new Array(128).fill(0),
    };
    render(
      <MemoryPanel
        memory={memory}
        memoryAddress={0}
        changed={[]}
        onNavigate={onNavigate}
        onPage={() => {}}
        hasSession
      />,
    );

    const input = screen.getByLabelText('Memory address in hexadecimal');
    for (const invalid of ['12ZZZ', '0x', '-1', '100000', '0x10 xyz']) {
      fireEvent.change(input, { target: { value: invalid } });
      fireEvent.submit(input.closest('form')!);
      expect(screen.getByTestId('memory-address-error')).toBeInTheDocument();
    }
    expect(onNavigate).not.toHaveBeenCalled();

    fireEvent.change(input, { target: { value: '0x0010' } });
    fireEvent.submit(input.closest('form')!);
    expect(screen.queryByTestId('memory-address-error')).not.toBeInTheDocument();
    expect(onNavigate).toHaveBeenCalledWith(0x10);
  });
});
