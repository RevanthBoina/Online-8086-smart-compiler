import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { MachinePanel } from './components/MachinePanel';
import type { MachineImage } from './engine';

const image: MachineImage = {
  origin: 0,
  entry: 0,
  codeSize: 3,
  dataSize: 0,
  bytes: new Uint8Array([0xb8, 0x34, 0x12]),
  sourceValues: [],
  instructions: [
    {
      address: 0,
      line: 1,
      column: 1,
      length: 13,
      mnemonic: 'MOV',
      bytes: new Uint8Array([0xb8, 0x34, 0x12]),
      opcode: 0xb8,
      modrmOffset: null,
      fields: [{ kind: 'immediate', offset: 1, width: 16, value: 0x1234 }],
    },
  ],
};

describe('machine code inspector', () => {
  it('shows encoded fields, prevents stale downloads, and navigates to source', () => {
    const onSelect = vi.fn();
    const refresh = vi.fn();
    const view = render(
      <MachinePanel
        image={image}
        stale={false}
        error={null}
        onRefresh={refresh}
        onSelect={onSelect}
      />,
    );
    expect(screen.getByText('B8 34 12')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Inspect immediate' }));
    expect(screen.getByText('Unsigned: 4660')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'L1' }));
    expect(onSelect).toHaveBeenCalledWith(1, 1);
    view.rerender(
      <MachinePanel image={image} stale error={null} onRefresh={refresh} onSelect={onSelect} />,
    );
    expect(screen.getByRole('button', { name: 'Download .bin' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'L1' })).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: 'Refresh' }));
    expect(refresh).toHaveBeenCalledOnce();
  });
});
