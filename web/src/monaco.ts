import { loader } from '@monaco-editor/react';
// Import the editor's public API only, not the `monaco-editor` barrel file: the
// barrel registers every bundled language (about 90 of them) as lazy chunks.
import * as monaco from 'monaco-editor/esm/vs/editor/editor.api';
import EditorWorker from 'monaco-editor/esm/vs/editor/editor.worker?worker';

// Bundle Monaco locally rather than loading it from a CDN.
self.MonacoEnvironment = { getWorker: () => new EditorWorker() };
loader.config({ monaco });
