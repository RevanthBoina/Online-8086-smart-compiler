import type { EngineConnection } from '../useCompiler';

type Props = {
  connection: EngineConnection;
  theme: 'dark' | 'light';
  onToggleTheme: () => void;
  onOpenManual: () => void;
};

/** Application identity and the controls that are needed from anywhere. */
export function Header({ connection, theme, onToggleTheme, onOpenManual }: Props) {
  const tone = connection.kind === 'ready' ? 'ok' : connection.kind === 'error' ? 'bad' : 'wait';
  const status =
    connection.kind === 'ready'
      ? 'Ready'
      : connection.kind === 'error'
        ? 'Unavailable'
        : 'Connecting…';
  const detail =
    connection.kind === 'ready' ? 'WASM' : connection.kind === 'error' ? 'error' : null;
  return (
    <header className="app-header">
      <div className="brand">
        <span className="brand-mark" aria-hidden="true">
          86
        </span>
        <div className="brand-text">
          <h1>
            8086 Smart Compiler<span className="accent">.</span>
          </h1>
          <p className="brand-sub">Engineering Workbench · real mode</p>
        </div>
      </div>
      <div className="header-meta">
        <span
          className={`engine-status ${tone}`}
          role="status"
          aria-label="Engine connection"
          aria-live="polite"
        >
          <span className="status-led" aria-hidden="true" />
          {status}
          {detail ? <small aria-hidden="true">{detail}</small> : null}
        </span>
        <button type="button" className="btn ghost" onClick={onOpenManual}>
          Instruction manual
        </button>
        <button
          type="button"
          className="btn ghost"
          onClick={onToggleTheme}
          aria-label={`Switch to ${theme === 'dark' ? 'light' : 'dark'} theme`}
        >
          {theme === 'dark' ? 'Light' : 'Dark'}
        </button>
      </div>
    </header>
  );
}
