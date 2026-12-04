import { useCallback, useEffect, useRef, useState } from 'react';
import Editor, { type OnMount } from '@monaco-editor/react';
import type * as Monaco from 'monaco-editor';
import { Header } from './components/Header';
import { Controls } from './components/Controls';
import { RegisterPanel } from './components/RegisterPanel';
import { FlagsPanel } from './components/FlagsPanel';
import { MemoryPanel } from './components/MemoryPanel';
import { DiagnosticsPanel } from './components/DiagnosticsPanel';
import { HistoryPanel } from './components/HistoryPanel';
import { examples } from './examples';
import { registerAssemblyLanguage, LANGUAGE_ID } from './assemblyLanguage';
import { useCompiler } from './useCompiler';
import type { Diagnostic } from './engine';
import { hex } from './format';

/** Convert assembler diagnostics into Monaco markers. */
function toMarkers(diagnostics: Diagnostic[], monaco: typeof Monaco): Monaco.editor.IMarkerData[] {
  return diagnostics.map(diagnostic => ({
    severity:
      diagnostic.severity === 'error'
        ? monaco.MarkerSeverity.Error
        : monaco.MarkerSeverity.Warning,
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
  const [selectedExample, setSelectedExample] = useState(examples[0].id);
  const editorRef = useRef<Monaco.editor.IStandaloneCodeEditor | null>(null);
  const monacoRef = useRef<typeof Monaco | null>(null);
  const decorations = useRef<Monaco.editor.IEditorDecorationsCollection | null>(null);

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

  const loadExample = (id: string) => {
    const example = examples.find(candidate => candidate.id === id) ?? examples[0];
    setSelectedExample(example.id);
    compiler.setSource(example.source);
  };

  const clearEditor = () => {
    setSelectedExample('');
    compiler.setSource('; New file — write 8086 assembly here\n\n');
  };

  const registers = compiler.session?.registers ?? null;
  const changedRegisters = new Set(
    (compiler.session?.lastStep?.registerChanges ?? []).map(change => change.register),
  );
  const changedFlags = new Set((compiler.session?.lastStep?.flagChanges ?? []).map(change => change.flag));
  const ipChanged = Boolean(compiler.session?.lastStep && compiler.session.lastStep.ipBefore !== compiler.session.lastStep.ipAfter);

  return (
    <div className="app">
      <Header connection={compiler.connection} fileName={compiler.fileName} />

      {compiler.connection.kind === 'error' ? (
        <div className="engine-alert" role="alert">
          <strong>The WebAssembly engine could not start ({compiler.connection.reason}).</strong>
          <p>{compiler.connection.message}</p>
          <p className="mono small">
            Run <code>npm run build:wasm</code> and reload. The editor stays usable, but nothing can be assembled or executed without the Rust module.
          </p>
        </div>
      ) : null}

      <main className="layout">
        <section className="column editor-column">
          <div className="panel editor-panel">
            <div className="panel-heading editor-heading">
              <strong>Editor</strong>
              <div className="editor-tools">
                <label>
                  <span className="sr-only">Load example</span>
                  <select value={selectedExample} onChange={event => loadExample(event.target.value)} aria-label="Load an example program">
                    {examples.map(example => (
                      <option key={example.id} value={example.id}>
                        {example.name}
                      </option>
                    ))}
                    {selectedExample === '' ? <option value="">Custom source</option> : null}
                  </select>
                </label>
                <button type="button" className="btn tiny" onClick={clearEditor}>
                  Clear
                </button>
                <button type="button" className="btn tiny" onClick={() => loadExample(selectedExample || examples[0].id)}>
                  Reset editor
                </button>
              </div>
            </div>
            <div className="editor">
              <Editor
                value={compiler.source}
                language={LANGUAGE_ID}
                theme="vs-dark"
                onChange={value => compiler.setSource(value ?? '')}
                onMount={setupEditor}
                options={{
                  minimap: { enabled: false },
                  fontSize: 14,
                  lineHeight: 22,
                  padding: { top: 14, bottom: 14 },
                  scrollBeyondLastLine: false,
                  automaticLayout: true,
                  tabSize: 4,
                  renderLineHighlight: 'line',
                  fontFamily: "'JetBrains Mono', ui-monospace, monospace",
                  fixedOverflowWidgets: true,
                }}
              />
            </div>
            <Controls compiler={compiler} />
            <div className="editor-footer">
              <span className="mono">{compiler.fileName}</span>
              <span className="muted">
                8086 assembly · {compiler.report?.program ? `${compiler.report.program.codeSize} bytes of code` : 'not assembled'}
              </span>
            </div>
          </div>

          <DiagnosticsPanel
            report={compiler.report}
            fault={compiler.runtimeFault}
            busy={compiler.busy}
            error={compiler.error}
            onSelect={jumpTo}
          />
        </section>

        <section className="column state-column">
          <div className="state-top">
            <RegisterPanel
              registers={registers}
              changed={changedRegisters}
              ip={compiler.session?.ip ?? 0}
              ipChanged={ipChanged}
            />
            <FlagsPanel flags={compiler.session?.flags ?? null} changed={changedFlags} />
          </div>

          <div className="run-summary">
            <div>
              <span className="stat-label">Status</span>
              <strong>{compiler.session?.status ?? 'no program'}</strong>
            </div>
            <div>
              <span className="stat-label">Steps</span>
              <strong>{compiler.session?.stepCount ?? 0}</strong>
            </div>
            <div>
              <span className="stat-label">IP</span>
              <strong>{hex(compiler.session?.ip ?? 0)}</strong>
            </div>
            <div>
              <span className="stat-label">History</span>
              <strong>
                {compiler.session?.historyLength ?? 0}/{compiler.session?.historyLimit ?? compiler.historyLimit}
              </strong>
            </div>
          </div>

          <MemoryPanel
            memory={compiler.memory}
            memoryAddress={compiler.memoryAddress}
            changed={compiler.changedAddresses}
            onNavigate={compiler.goToMemory}
            onPage={compiler.pageMemory}
            hasSession={Boolean(compiler.session)}
          />

          <HistoryPanel
            history={compiler.history}
            limit={compiler.historyLimit}
            dropped={compiler.session?.droppedHistory ?? 0}
            onLimit={compiler.setHistoryLimit}
            onSelect={jumpTo}
            status={compiler.session?.status ?? 'no program'}
          />
        </section>
      </main>

      <footer className="app-footer">
        <span>
          8086 Smart Compiler <span className="footer-dot">●</span> Rust assembler and interpreter compiled to WebAssembly
        </span>
        <span className="muted">No backend · everything runs in your browser</span>
      </footer>
    </div>
  );
}
