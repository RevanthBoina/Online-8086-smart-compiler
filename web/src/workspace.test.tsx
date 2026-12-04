import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from './App';

vi.mock('@monaco-editor/react', () => ({ default: () => <div>Editor mock</div> }));
vi.mock('./engine', () => ({ loadEngine: () => new Promise(() => {}), EngineError: class extends Error {} }));

afterEach(() => { cleanup(); localStorage.clear(); });

describe('focused workspace', () => {
  it('keeps panels hidden until selected and closes them', () => {
    render(<App />);
    expect(screen.queryByLabelText('Inspector')).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Inspector' }));
    expect(screen.getByLabelText('Inspector')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'CPU' })).toHaveAttribute('aria-pressed', 'true');
    fireEvent.click(screen.getByRole('button', { name: 'Flags' }));
    expect(screen.getByRole('button', { name: 'Flags' })).toHaveAttribute('aria-pressed', 'true');
    fireEvent.click(screen.getByRole('button', { name: 'Close inspector' }));
    expect(screen.queryByLabelText('Inspector')).not.toBeInTheDocument();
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
