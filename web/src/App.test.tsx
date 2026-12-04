import { render, screen, waitFor } from '@testing-library/react';
import { expect, it, vi } from 'vitest';
import App from './App';
vi.mock('@monaco-editor/react', () => ({ default: () => <div>Editor placeholder</div> }));
vi.mock('./engine', () => ({ loadEngine: async () => ({ abiVersion: 1 }) }));
it('shows the connected engine and editor', async () => {
  render(<App />);
  expect(screen.getByText('Editor placeholder')).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('ABI v1'));
});
