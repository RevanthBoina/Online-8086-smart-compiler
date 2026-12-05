import type { EngineConnection } from '../useCompiler';

type Props = {
  connection: EngineConnection;
  theme: 'dark' | 'light';
  onToggleTheme: () => void;
  onOpenManual: () => void;
};

/** Application identity and frequently needed workspace actions. */
export function Header({ connection, theme, onToggleTheme, onOpenManual }: Props) {
  const tone = connection.kind === 'ready' ? 'ok' : connection.kind === 'error' ? 'bad' : 'wait';
  const status = connection.kind === 'ready' ? 'Ready' : connection.kind === 'error' ? 'Unavailable' : 'Connecting…';
  return (
    <header className="app-header">
      <div className="brand">
        <span className="brand-mark" aria-hidden="true">86</span>
        <h1>8086 Smart Compiler<span className="accent">.</span></h1>
      </div>
      <div className="header-meta">
        <span className={`engine-status ${tone}`} role="status" aria-label="Engine connection" aria-live="polite">{status}</span>
        <button className="btn" onClick={onOpenManual}>Instruction manual</button>
        <button className="btn" onClick={onToggleTheme} aria-label={`Switch to ${theme === 'dark' ? 'light' : 'dark'} theme`}>{theme === 'dark' ? '☀ Light' : '☾ Dark'}</button>
      </div>
    </header>
  );
}
