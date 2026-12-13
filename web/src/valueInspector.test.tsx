import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { ValueInspector } from './components/ValueInspector';

describe('contextual value inspector', () => {
  it('shows signed and unsigned interpretations and closes with Escape', () => {
    render(
      <ValueInspector label="AL" value={255} width={8}>
        FF
      </ValueInspector>,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Inspect AL' }));
    expect(screen.getByText('Unsigned: 255')).toBeInTheDocument();
    expect(screen.getByText('Signed: -1')).toBeInTheDocument();
    expect(screen.getByText('Binary: 1111 1111')).toBeInTheDocument();
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });
  it('keeps physical addresses unsigned and untruncated', () => {
    render(
      <ValueInspector label="Address" value={0xabcde} width={20} address>
        address
      </ValueInspector>,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Inspect Address' }));
    expect(screen.getByText('Hex: ABCDE')).toBeInTheDocument();
    expect(screen.queryByText(/Signed:/)).not.toBeInTheDocument();
  });
});
