import type { EngineConnection } from '../useCompiler';

type Props = {
  connection: EngineConnection;
  fileName: string;
  theme: 'dark' | 'light';
  onToggleTheme: () => void;
};

const ENGINE_LABEL: Record<string, string> = {
  loading: 'Connecting to WebAssembly…',
  ready: 'Rust engine · WebAssembly',
  error: 'Engine unavailable',
};

/** Application header: identity, engine status, file name. */
export function Header({ connection, fileName, theme, onToggleTheme }: Props) {
  const tone = connection.kind === 'ready' ? 'ok' : connection.kind === 'error' ? 'bad' : 'wait';
  return (
    <header className="app-header">
      <div className="brand">
        <span className="brand-mark" aria-hidden="true">86</span>
        <div>
          <p className="eyebrow">Browser-based 8086 toolchain</p>
          <h1>
            8086 Smart Compiler<span className="accent">.</span>
          </h1>
        </div>
      </div>

      <div className="header-meta">
        <button className="btn" onClick={onToggleTheme} aria-label={`Switch to ${theme === 'dark' ? 'light' : 'dark'} theme`}>{theme === 'dark' ? '☀ Light' : '☾ Dark'}</button>
        <div className="file-chip" title="The file currently open in the editor">
          <span className="file-icon" aria-hidden="true">▤</span>
          {fileName}
        </div>
        <div className={`engine-status ${tone}`} role="status" aria-label="Engine connection" aria-live="polite">
          <span className="pulse" aria-hidden="true" />
          <span>
            {ENGINE_LABEL[connection.kind]}
            {connection.kind === 'ready' ? <small>ABI v{connection.engine.abiVersion}</small> : null}
          </span>
        </div>
      </div>
    </header>
  );
}
