import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from './App';

vi.mock('@monaco-editor/react', () => ({ default: () => <div>Editor mock</div> }));
vi.mock('./engine', () => ({
  loadEngine: () => new Promise(() => {}),
  EngineError: class extends Error {},
}));

afterEach(() => {
  cleanup();
  localStorage.clear();
});

describe('focused workspace', () => {
  it('opens the CPU inspector by default and can close and reopen it', () => {
    render(<App />);
    expect(screen.getByLabelText('Inspector')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'CPU' })).toHaveAttribute('aria-pressed', 'true');
    fireEvent.click(screen.getByRole('button', { name: 'Flags' }));
    expect(screen.getByRole('button', { name: 'Flags' })).toHaveAttribute('aria-pressed', 'true');
    fireEvent.click(screen.getByRole('button', { name: 'Close inspector' }));
    expect(screen.queryByLabelText('Inspector')).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Inspector' }));
    expect(screen.getByRole('button', { name: 'CPU' })).toHaveAttribute('aria-pressed', 'true');
  });
  it('puts execution controls beside Editor and opens the manual on demand', () => {
    render(<App />);
    const heading = screen.getByText('Editor').closest('.editor-heading');
    expect(heading).toContainElement(screen.getByTestId('control-assemble'));
    expect(heading).toContainElement(screen.getByTestId('control-run'));
    expect(heading).toContainElement(screen.getByTestId('control-step'));
    expect(heading).toContainElement(screen.getByTestId('control-back'));
    expect(heading).toContainElement(screen.getByTestId('control-reset'));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    const manualButton = screen.getByRole('button', { name: 'Instruction manual' });
    manualButton.focus();
    fireEvent.click(manualButton);
    expect(screen.getByRole('dialog', { name: 'Instruction manual' })).toBeInTheDocument();
    expect(screen.getByText('Supported instructions')).toBeInTheDocument();
    expect(screen.getByText('Registers and flags')).toBeInTheDocument();
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(manualButton).toHaveFocus();
  });
  it('persists the selected theme', () => {
    const view = render(<App />);
    expect(document.documentElement.dataset.theme).toBe('dark');
    fireEvent.click(screen.getByRole('button', { name: 'Switch to light theme' }));
    expect(localStorage.getItem('8086-theme')).toBe('light');
    view.unmount();
    render(<App />);
    expect(document.documentElement.dataset.theme).toBe('light');
  });
});
