import { useCallback, useEffect, useRef, useState } from 'react';
import Editor, { type OnMount } from '@monaco-editor/react';
import type * as Monaco from 'monaco-editor/esm/vs/editor/editor.api';
import { Header } from './components/Header';
import { Controls, ExecutionOptions } from './components/Controls';
import { InstructionManual } from './components/InstructionManual';
import { RegisterPanel } from './components/RegisterPanel';
import { FlagsPanel } from './components/FlagsPanel';
import { MemoryPanel } from './components/MemoryPanel';
import { DiagnosticsPanel } from './components/DiagnosticsPanel';
import { HistoryPanel } from './components/HistoryPanel';
import { MachinePanel } from './components/MachinePanel';
import type { MachineImage, SourceValue } from './engine';
import { ValueInspector } from './components/ValueInspector';
import { examples } from './examples';
import { registerAssemblyLanguage, setExecutedMnemonics, LANGUAGE_ID } from './assemblyLanguage';
import { useCompiler } from './useCompiler';
import type { Diagnostic } from './engine';

/** Convert assembler diagnostics into Monaco markers. */
function toMarkers(diagnostics: Diagnostic[], monaco: typeof Monaco): Monaco.editor.IMarkerData[] {
  return diagnostics.map((diagnostic) => ({
    severity:
      diagnostic.severity === 'error' ? monaco.MarkerSeverity.Error : monaco.MarkerSeverity.Warning,
    message: `${diagnostic.code}: ${diagnostic.message}`,
    source: '8086 assembler',
    startLineNumber: diagnostic.line,
    startColumn: diagnostic.column,
    endLineNumber: diagnostic.line,
    endColumn: diagnostic.column + Math.max(1, diagnostic.length),
  }));
}

export default function App() {
  const compiler = useCompiler();
  const [theme, setTheme] = useState<'dark' | 'light'>(() => {
    try {
      return localStorage.getItem('8086-theme') === 'light' ? 'light' : 'dark';
    } catch {
      return 'dark';
    }
  });
  const [panel, setPanel] = useState<string | null>('CPU');
  const [manualOpen, setManualOpen] = useState(false);
  const closeManual = useCallback(() => setManualOpen(false), []);
  const [machine, setMachine] = useState<{ source: string; image: MachineImage } | null>(null);
  const [machineError, setMachineError] = useState<string | null>(null);
  const [sourceValue, setSourceValue] = useState<{
    source: string;
    value: SourceValue;
    original: string;
  } | null>(null);
  const [sourceValueError, setSourceValueError] = useState<string | null>(null);
  const refreshMachine = () => {
    if (!compiler.engine) return;
    try {
      setMachine({ source: compiler.source, image: compiler.engine.encode(compiler.source) });
      setMachineError(null);
    } catch (error) {
      setMachineError(error instanceof Error ? error.message : String(error));
      setMachine(null);
    }
  };
  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    try {
      localStorage.setItem('8086-theme', theme);
    } catch {
      /* storage can be disabled */
    }
  }, [theme]);
  useEffect(() => {
    if (compiler.engine) setExecutedMnemonics(compiler.engine.supportedMnemonics());
  }, [compiler.engine]);
  const [selectedExample, setSelectedExample] = useState(examples[0].id);
  const editorRef = useRef<Monaco.editor.IStandaloneCodeEditor | null>(null);
  const monacoRef = useRef<typeof Monaco | null>(null);
  const decorations = useRef<Monaco.editor.IEditorDecorationsCollection | null>(null);

  // Presentation-only Monaco themes that match the workbench palette.
  const setupThemes = (monaco: typeof Monaco) => {
    monaco.editor.defineTheme('asm-dark', {
      base: 'vs-dark',
      inherit: true,
      rules: [],
      colors: {
        'editor.background': '#0f141c',
        'editor.foreground': '#e7ecf2',
        'editorLineNumber.foreground': '#4f5c6c',
        'editorLineNumber.activeForeground': '#aeb9c7',
        'editorGutter.background': '#0f141c',
        'editor.lineHighlightBackground': '#151d27',
        'editor.selectionBackground': '#213a5c',
        'editor.inactiveSelectionBackground': '#1a2431',
        'editorCursor.foreground': '#4c8dff',
        'editorIndentGuide.background1': '#1f2833',
        'editorIndentGuide.activeBackground1': '#2b3746',
        'editorWidget.background': '#131a24',
        'editorWidget.border': '#2b3746',
        'editorSuggestWidget.background': '#131a24',
        'editorSuggestWidget.selectedBackground': '#22303f',
        'editorHoverWidget.background': '#131a24',
        'editorHoverWidget.border': '#2b3746',
        'scrollbarSlider.background': '#2b374680',
        'scrollbarSlider.hoverBackground': '#3a4a5b99',
        'editorBracketMatch.background': '#22303f',
        'editorBracketMatch.border': '#4c8dff',
      },
    });
    monaco.editor.defineTheme('asm-light', {
      base: 'vs',
      inherit: true,
      rules: [],
      colors: {
        'editor.background': '#ffffff',
        'editor.foreground': '#0e1520',
        'editorLineNumber.foreground': '#9aa6b4',
        'editorLineNumber.activeForeground': '#3a4655',
        'editorGutter.background': '#ffffff',
        'editor.lineHighlightBackground': '#f4f6f9',
        'editor.selectionBackground': '#dbe6fb',
        'editor.inactiveSelectionBackground': '#e7edf6',
        'editorCursor.foreground': '#1d4ed8',
        'editorIndentGuide.background1': '#e6eaf0',
        'editorIndentGuide.activeBackground1': '#c3ccd8',
        'editorWidget.background': '#ffffff',
        'editorWidget.border': '#c3ccd8',
        'editorSuggestWidget.background': '#ffffff',
        'editorSuggestWidget.selectedBackground': '#eaf0fb',
        'editorHoverWidget.background': '#ffffff',
        'editorHoverWidget.border': '#c3ccd8',
        'scrollbarSlider.background': '#c3ccd880',
        'scrollbarSlider.hoverBackground': '#a9b4c299',
      },
    });
  };

  const setupEditor: OnMount = (editor, monaco) => {
    editorRef.current = editor;
    monacoRef.current = monaco;
    registerAssemblyLanguage(monaco);
    const model = editor.getModel();
    if (model) monaco.editor.setModelLanguage(model, LANGUAGE_ID);
    editor.updateOptions({ glyphMargin: true });
  };

  // Highlight the instruction that produced the current state.
  useEffect(() => {
    const editor = editorRef.current;
    const monaco = monacoRef.current;
    if (!editor || !monaco) return;
    const line = compiler.highlightAddress;
    if (line === null) {
      decorations.current?.clear();
      return;
    }
    const range = new monaco.Range(line, 1, line, 1);
    const options: Monaco.editor.IModelDeltaDecoration = {
      range,
      options: {
        isWholeLine: true,
        className: 'current-instruction-line',
        glyphMarginClassName: 'current-instruction-glyph',
      },
    };
    if (decorations.current) {
      decorations.current.set([options]);
    } else {
      decorations.current = editor.createDecorationsCollection([options]);
    }
    editor.revealLineInCenterIfOutsideViewport(line);
  }, [compiler.highlightAddress]);

  // Publish diagnostics as Monaco markers.
  useEffect(() => {
    const monaco = monacoRef.current;
    const model = editorRef.current?.getModel();
    if (!monaco || !model) return;
    monaco.editor.setModelMarkers(model, 'asm8086', toMarkers(compiler.diagnostics, monaco));
  }, [compiler.diagnostics]);

  const jumpTo = useCallback((line: number, column: number) => {
    const editor = editorRef.current;
    if (!editor) return;
    editor.revealLineInCenter(line);
    editor.setPosition({ lineNumber: line, column });
    editor.focus();
  }, []);

  const inspectSourceValue = () => {
    const position = editorRef.current?.getPosition();
    if (!position || !compiler.engine) return;
    try {
      const image = compiler.engine.encode(compiler.source);
      const value = image.sourceValues.find(
        (item) =>
          item.line === position.lineNumber &&
          position.column >= item.column &&
          position.column < item.column + item.length,
      );
      if (!value) {
        setSourceValue(null);
        setSourceValueError('Place the cursor on a resolved numeric expression.');
        return;
      }
      const line = compiler.source.split('\n')[value.line - 1];
      const original = line?.slice(value.column - 1, value.column - 1 + value.length) ?? '';
      setSourceValue({ source: compiler.source, value, original });
      setSourceValueError(null);
    } catch (error) {
      setSourceValue(null);
      setSourceValueError(error instanceof Error ? error.message : String(error));
    }
  };

  const loadExample = (id: string) => {
    const example = examples.find((candidate) => candidate.id === id) ?? examples[0];
    setSelectedExample(example.id);
    compiler.setSource(example.source);
  };

  const clearEditor = () => {
    setSelectedExample('');
    compiler.setSource('; New file — write 8086 assembly here\n\n');
  };

  const registers = compiler.session?.registers ?? null;
  const changedRegisters = new Set(
    (compiler.session?.lastStep?.registerChanges ?? []).map((change) => change.register),
  );
  const changedFlags = new Set(
    (compiler.session?.lastStep?.flagChanges ?? []).map((change) => change.flag),
  );
  const ipChanged = Boolean(
    compiler.session?.lastStep &&
    compiler.session.lastStep.ipBefore !== compiler.session.lastStep.ipAfter,
  );

  // Read-only status facts for the strip; all values come from the engine session.
  const exampleName =
    examples.find((example) => example.id === selectedExample)?.name ?? 'Custom source';
  const session = compiler.session;
  const errorCount = compiler.diagnostics.filter(
    (diagnostic) => diagnostic.severity === 'error',
  ).length;
  const warningCount = compiler.diagnostics.filter(
    (diagnostic) => diagnostic.severity === 'warning',
  ).length;
  const buildState = !compiler.report
    ? { tone: '', label: 'Not assembled' }
    : compiler.report.success
      ? { tone: 'ok', label: `${compiler.report.program?.instructionCount ?? 0} instructions` }
      : { tone: 'bad', label: `${errorCount} error${errorCount === 1 ? '' : 's'}` };
  const runState = compiler.running ? 'running' : (session?.status ?? 'no program');
  // The strip carries an instrument-style token; the full sentence lives in the
  // editor's run rail, which stays the single source for that wording.
  const sessionToken = (session?.terminated ? `exit ${session.exitCode}` : runState).toUpperCase();
  const sessionTone =
    session?.fault || runState === 'faulted'
      ? 'bad'
      : runState === 'halted' || session?.terminated
        ? 'done'
        : '';

  return (
    <div className="app">
      <Header
        connection={compiler.connection}
        theme={theme}
        onToggleTheme={() => setTheme(theme === 'dark' ? 'light' : 'dark')}
        onOpenManual={() => setManualOpen(true)}
      />
      {manualOpen && <InstructionManual onClose={closeManual} />}

      {compiler.connection.kind === 'error' ? (
        <div className="engine-alert" role="alert">
          <strong>The WebAssembly engine could not start ({compiler.connection.reason}).</strong>
          <p>{compiler.connection.message}</p>
          <p className="mono small">
            Refresh the page and check your connection. The editor stays usable, but execution
            requires the Rust module.
            {import.meta.env.DEV ? (
              <>
                {' '}
                For local development, run <code>npm run build:wasm</code>.
              </>
            ) : null}
          </p>
        </div>
      ) : null}

      <div className="status-strip">
        <div className="strip-group">
          <span className="strip-label">Source</span>
          <span className="mono">{exampleName}</span>
          <span className="sep" aria-hidden="true" />
          <span className="strip-label">Build</span>
          <span
            className={`build-state ${buildState.tone}`}
            aria-live="polite"
            data-testid="build-state"
          >
            {buildState.label}
          </span>
          {warningCount > 0 && (
            <>
              <span className="sep" aria-hidden="true" />
              <span className="mono muted">
                {warningCount} warning{warningCount === 1 ? '' : 's'}
              </span>
            </>
          )}
          <span className="sep" aria-hidden="true" />
          <span className="strip-label">Session</span>
          <span className={`session-chip ${sessionTone}`} data-testid="session-state">
            {sessionToken}
          </span>
          <span className="sep" aria-hidden="true" />
          <span className="strip-label">Steps</span>
          <span className="mono" data-testid="step-count">
            {session?.stepCount ?? 0}
          </span>
        </div>
        <div className="strip-actions">
          {compiler.error && (
            <span className="compatibility-error" role="alert">
              {compiler.error}
            </span>
          )}
          {!panel && (
            <button
              type="button"
              className="btn tiny"
              onClick={() => setPanel('CPU')}
              aria-expanded={false}
            >
              Inspector
            </button>
          )}
          {(errorCount > 0 || compiler.runtimeFault || compiler.error) && (
            <button
              type="button"
              className="btn tiny error-indicator"
              onClick={() => setPanel('Diagnostics')}
            >
              Errors · View diagnostics
            </button>
          )}
        </div>
      </div>
      <main className="layout">
        <section className="column editor-column">
          <div className="panel editor-panel">
            <div className="panel-heading editor-heading">
              <div className="panel-title">
                <strong>Editor</strong>
                {compiler.dirty ? <span className="tag">modified</span> : null}
              </div>
              <Controls compiler={compiler} />
            </div>
            <div className="editor">
              <Editor
                value={compiler.source}
                language={LANGUAGE_ID}
                theme={theme === 'dark' ? 'asm-dark' : 'asm-light'}
                beforeMount={setupThemes}
                onChange={(value) => compiler.setSource(value ?? '')}
                onMount={setupEditor}
                options={{
                  minimap: { enabled: false },
                  fontSize: 14,
                  lineHeight: 22,
                  padding: { top: 14, bottom: 14 },
                  scrollBeyondLastLine: false,
                  automaticLayout: true,
                  tabSize: 4,
                  // The dialect uses `[`/`]` for memory operands only; the lexer
                  // has no parenthesised syntax, so autoclosing `(` would invite
                  // characters it rejects.
                  autoClosingBrackets: 'never',
                  autoSurround: 'never',
                  renderLineHighlight: 'line',
                  fontFamily: "'JetBrains Mono', ui-monospace, monospace",
                  fixedOverflowWidgets: true,
                }}
              />
            </div>
            <ExecutionOptions compiler={compiler} />
          </div>

          <details className="editor-options">
            <summary>Editor options</summary>
            <div className="editor-tools">
              <label>
                <span className="sr-only">Load example</span>
                <select
                  value={selectedExample}
                  onChange={(event) => loadExample(event.target.value)}
                  aria-label="Load an example program"
                >
                  {examples.map((example) => (
                    <option key={example.id} value={example.id}>
                      {example.name}
                    </option>
                  ))}
                  {selectedExample === '' ? <option value="">Custom source</option> : null}
                </select>
              </label>
              <button
                type="button"
                className="btn tiny"
                disabled={!compiler.engine}
                onClick={inspectSourceValue}
              >
                Inspect value at cursor
              </button>
              {sourceValue?.source === compiler.source && (
                <ValueInspector
                  key={`${sourceValue.value.line}:${sourceValue.value.column}:${sourceValue.original}`}
                  label="Source expression"
                  value={sourceValue.value.value}
                  width={sourceValue.value.width}
                  address={sourceValue.value.address}
                  original={sourceValue.original}
                >
                  {sourceValue.original}
                </ValueInspector>
              )}
              {sourceValueError && <span role="status">{sourceValueError}</span>}
              <span className="sep" aria-hidden="true" />
              <button type="button" className="btn tiny" onClick={clearEditor}>
                Clear
              </button>
              <button
                type="button"
                className="btn tiny"
                onClick={() => loadExample(selectedExample || examples[0].id)}
              >
                Reset editor
              </button>
            </div>
          </details>
        </section>
        {panel && (
          <aside className="inspector" aria-label="Inspector">
            <div className="inspector-header">
              <div className="panel-title">
                <strong>Inspector</strong>
                <span className="tag">{panel.toLowerCase()}</span>
              </div>
              <button
                type="button"
                className="btn tiny ghost"
                onClick={() => setPanel(null)}
                aria-label="Close inspector"
              >
                Close ✕
              </button>
            </div>
            <nav className="inspector-tabs" aria-label="Inspector views">
              {['CPU', 'Flags', 'Memory', 'History', 'Machine', 'Output', 'Diagnostics'].map(
                (name) => (
                  <button
                    key={name}
                    type="button"
                    className="btn"
                    aria-pressed={panel === name}
                    onClick={() => setPanel(name)}
                  >
                    {name}
                  </button>
                ),
              )}
            </nav>
            <div className="inspector-content">
              {panel === 'CPU' && (
                <RegisterPanel
                  registers={registers}
                  changed={changedRegisters}
                  ip={compiler.session?.ip ?? 0}
                  ipChanged={ipChanged}
                />
              )}
              {panel === 'Flags' && (
                <FlagsPanel flags={compiler.session?.flags ?? null} changed={changedFlags} />
              )}
              {panel === 'Memory' && (
                <MemoryPanel
                  memory={compiler.memory}
                  memoryAddress={compiler.memoryAddress}
                  changed={compiler.changedAddresses}
                  onNavigate={compiler.goToMemory}
                  onPage={compiler.pageMemory}
                  hasSession={Boolean(compiler.session)}
                />
              )}
              {panel === 'History' && (
                <HistoryPanel
                  history={compiler.history}
                  limit={compiler.historyLimit}
                  dropped={compiler.session?.droppedHistory ?? 0}
                  onLimit={compiler.setHistoryLimit}
                  onSelect={jumpTo}
                  status={compiler.session?.status ?? 'no program'}
                  revision={compiler.session?.revision ?? 0}
                  dirty={compiler.dirty}
                />
              )}
              {panel === 'Machine' && (
                <MachinePanel
                  image={machine?.image ?? null}
                  stale={Boolean(machine && machine.source !== compiler.source)}
                  error={machineError}
                  onRefresh={refreshMachine}
                  onSelect={jumpTo}
                />
              )}
              {panel === 'Output' && (
                <section className="panel output-panel" aria-label="Program output">
                  <div className="panel-heading">
                    <div className="panel-title">
                      <strong>Output</strong>
                      <span className="tag">DOS</span>
                    </div>
                    <span className="panel-meta">
                      {compiler.session?.output
                        ? `${compiler.session.output.length} chars`
                        : 'empty'}
                    </span>
                  </div>
                  <pre className="output">{compiler.session?.output || 'No output yet.'}</pre>
                </section>
              )}
              {panel === 'Diagnostics' && (
                <DiagnosticsPanel
                  report={compiler.report}
                  fault={compiler.runtimeFault}
                  busy={compiler.busy}
                  error={compiler.error}
                  onSelect={jumpTo}
                />
              )}
            </div>
          </aside>
        )}
      </main>
    </div>
  );
}
