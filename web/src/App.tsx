import { useEffect, useState } from 'react';
import Editor, { type OnMount } from '@monaco-editor/react';
import { loadEngine } from './engine';

const sample = `; Welcome to Assembly Lab\n; The execution engine is coming in a later phase.\n\nMOV AX, 1234h\nMOV BX, 0002h\nADD AX, BX\nHLT\n`;

const setupEditor: OnMount = (_editor, monaco) => {
  if (!monaco.languages.getLanguages().some(language => language.id === 'asm8086')) {
    monaco.languages.register({ id: 'asm8086' });
    monaco.languages.setMonarchTokensProvider('asm8086', {
      ignoreCase: true,
      tokenizer: { root: [
        [/;.*/, 'comment'],
        [/\b(?:mov|add|sub|inc|dec|jmp|cmp|int|hlt|push|pop|loop|xor|and|or|nop)\b/, 'keyword'],
        [/\b(?:ax|bx|cx|dx|si|di|bp|sp|cs|ds|es|ss|ip|ah|al|bh|bl|ch|cl|dh|dl)\b/, 'variable'],
        [/\b[0-9][0-9a-f]*h?\b/, 'number'],
        [/[a-z_][\w]*:/, 'type.identifier'],
      ] },
    });
  }
  monaco.editor.setModelLanguage(_editor.getModel()!, 'asm8086');
};

export default function App() {
  const [status, setStatus] = useState('Loading WebAssembly engine…');
  const [error, setError] = useState(false);
  useEffect(() => {
    let active = true;
    loadEngine().then(engine => { if (active) setStatus(`WebAssembly engine ready · ABI v${engine.abiVersion}`); })
      .catch((err: unknown) => { if (active) { setError(true); setStatus(err instanceof Error ? err.message : 'Unable to load the WebAssembly engine.'); } });
    return () => { active = false; };
  }, []);
  return <main className="shell">
    <header><div><span className="eyebrow">A BROWSER-BASED 8086 WORKSPACE</span><h1>Assembly Lab<span>.</span></h1></div><span className="badge">FOUNDATION PREVIEW</span></header>
    <section className="intro"><div><p className="kicker">BUILD FROM THE BASICS</p><h2>Think in instructions.</h2><p>Write assembly, explore the machine, and see what happens one step at a time.</p></div><div className="chip">8086 <span> / </span> WORKSPACE</div></section>
    <section className="workspace"><div className="panel editor-panel"><div className="panel-heading"><div><span className="dot"/> <strong>Editor</strong><small> / main.asm</small></div><span className="tag">ASSEMBLY</span></div><div className="editor"><Editor defaultValue={sample} defaultLanguage="plaintext" theme="vs-dark" onMount={setupEditor} options={{ minimap: { enabled: false }, fontSize: 14, lineHeight: 25, padding: { top: 20 }, scrollBeyondLastLine: false, automaticLayout: true }} /></div><div className="editor-footer"><span>main.asm</span><span>8086 assembly</span></div></div>
    <aside className="panel side"><div className="panel-heading"><strong>Engine status</strong><span className="tag">WASM</span></div><div className="status-content"><div className={error ? 'status-icon error' : 'status-icon'}>{error ? '!' : '↗'}</div><h3>{error ? 'Engine unavailable' : status.startsWith('WebAssembly engine ready') ? 'Engine connected' : 'Connecting engine'}</h3><p role="status">{status}</p><div className="divider"/><p className="note-title">WHAT’S NEXT</p><p>The assembler, CPU simulation, and execution controls will arrive in the next phase.</p></div></aside></section>
    <footer><span>ASSEMBLY LAB <span className="footer-dot">●</span> FOUNDATION</span><span>Built for learning, one instruction at a time.</span></footer>
  </main>;
}
