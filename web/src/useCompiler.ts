/**
 * Compiler state machine.
 *
 * Every value here is the direct result of a WebAssembly call: `assemble`
 * returns the Rust assembler's report, and `step`/`run`/`continue`/`reset`
 * return the Rust session's own snapshot. Nothing is simulated locally, and a
 * failing call is reported as a failure instead of being retried silently.
 */
import { useCallback, useEffect, useRef, useState } from 'react';
import {
  Engine,
  EngineError,
  loadEngine,
  type AssemblyReport,
  type Diagnostic,
  type MemoryWindow,
  type SessionState,
  type StepRecord,
} from './engine';
import { DEFAULT_SOURCE, sourceFromLocation } from './examples';

export type EngineConnection =
  | { kind: 'loading' }
  | { kind: 'ready'; engine: Engine }
  | { kind: 'error'; reason: string; message: string };

export const RUN_BURST = 40;
export const MEMORY_WINDOW = 128;

export type Compiler = ReturnType<typeof useCompiler>;

function describeError(error: unknown): { reason: string; message: string } {
  if (error instanceof EngineError) return { reason: error.reason, message: error.message };
  if (error instanceof Error) return { reason: 'runtime', message: error.message };
  return { reason: 'runtime', message: String(error) };
}

function initialMemoryWindow(): MemoryWindow {
  return { address: 0, length: MEMORY_WINDOW, memorySize: 0x10_0000, bytes: new Array(MEMORY_WINDOW).fill(0) };
}

export function useCompiler() {
  const [connection, setConnection] = useState<EngineConnection>({ kind: 'loading' });
  const [source, setSource] = useState(
    () => sourceFromLocation(typeof window === 'undefined' ? '' : window.location.search) ?? DEFAULT_SOURCE,
  );
  const [fileName] = useState('main.asm');
  const [report, setReport] = useState<AssemblyReport | null>(null);
  const [session, setSession] = useState<SessionState | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [memoryAddress, setMemoryAddress] = useState(0);
  const [memory, setMemory] = useState<MemoryWindow>(initialMemoryWindow);
  const [highlightAddress, setHighlightAddress] = useState<number | null>(null);
  const [changedAddresses, setChangedAddresses] = useState<number[]>([]);
  const [historyLimit, setHistoryLimitState] = useState(64);
  const [history, setHistory] = useState<StepRecord[]>([]);
  const engineRef = useRef<Engine | null>(null);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const generation = useRef(0);
  const [running, setRunning] = useState(false);
  const cancelRun = useCallback(() => {
    generation.current++;
    if (timerRef.current !== null) clearTimeout(timerRef.current);
    timerRef.current = null;
    setRunning(false);
  }, []);

  useEffect(() => {
    let active = true;
    loadEngine()
      .then(engine => {
        if (!active) {
          engine.dispose();
          return;
        }
        engineRef.current = engine;
        setConnection({ kind: 'ready', engine });
      })
      .catch((failure: unknown) => {
        if (active) setConnection({ kind: 'error', ...describeError(failure) });
      });
    return () => {
      active = false;
      generation.current++;
      if (timerRef.current !== null) clearTimeout(timerRef.current);
      const engine = engineRef.current;
      engineRef.current = null;
      engine?.dispose();
    };
  }, []);

  const engine = connection.kind === 'ready' ? connection.engine : null;

  const refreshMemory = useCallback(
    (address: number, changes: StepRecord['memoryChanges'] = []) => {
      const active = engineRef.current;
      if (!active) return;
      try {
        setMemory(active.readMemory(address, MEMORY_WINDOW));
      } catch (failure) {
        setError(describeError(failure).message);
      }
      if (changes.length) {
        setChangedAddresses(changes.map(change => change.address));
      }
    },
    [],
  );

  /** Pull the bounded history buffer after anything that can execute. */
  const syncHistory = useCallback((expected: number) => {
    const active = engineRef.current;
    if (!active) return;
    if (expected === 0) {
      setHistory([]);
      return;
    }
    try {
      setHistory(active.history()?.history ?? []);
    } catch (failure) {
      setError(describeError(failure).message);
    }
  }, []);

  const applySession = useCallback(
    (next: SessionState) => {
      setSession(next);
      setHighlightAddress(next.lastStep ? next.lastStep.line : null);
      refreshMemory(memoryAddress, next.lastStep?.memoryChanges ?? []);
      syncHistory(next.historyLength);
    },
    [memoryAddress, refreshMemory, syncHistory],
  );

  /** Ask the session to retain a different number of step records. */
  const setHistoryLimit = useCallback((limit: number) => {
    setHistoryLimitState(limit);
    const active = engineRef.current;
    if (!active) return;
    try {
      const next = active.setHistoryLimit(limit);
      if (typeof next.historyLimit === 'number') {
        setSession(next);
        syncHistory(next.historyLength);
      }
    } catch (failure) {
      setError(describeError(failure).message);
    }
  }, [syncHistory]);

  const assemble = useCallback(() => {
    cancelRun();
    const active = engineRef.current;
    if (!active) return;
    setBusy(true);
    setError(null);
    try {
      const assembled = active.assemble(source);
      setReport(assembled);
      if (assembled.program) {
        active.setHistoryLimit(historyLimit);
        const state = active.sessionState();
        setSession(state);
        setHighlightAddress(null);
        setChangedAddresses([]);
        setHistory([]);
        refreshMemory(memoryAddress);
      } else {
        setSession(null);
        setHighlightAddress(null);
        setChangedAddresses([]);
        setHistory([]);
      }
    } catch (failure) {
      const described = describeError(failure);
      setError(described.message);
      setConnection({ kind: 'error', ...described });
    } finally {
      setBusy(false);
    }
  }, [cancelRun, historyLimit, memoryAddress, refreshMemory, source]);

  const step = useCallback(() => {
    const active = engineRef.current;
    if (!active || !session?.resumable) return;
    setBusy(true);
    setError(null);
    try {
      applySession(active.step());
    } catch (failure) {
      setError(describeError(failure).message);
    } finally {
      setBusy(false);
    }
  }, [applySession, session?.resumable]);

  const run = useCallback(() => {
    const active = engineRef.current;
    if (!active || !session?.resumable || running) return;
    const token = ++generation.current;
    setRunning(true);
    setError(null);
    const batch = () => {
      if (token !== generation.current || engineRef.current !== active) return;
      try {
        const next = active.run(RUN_BURST);
        applySession(next);
        if (next.resumable) timerRef.current = setTimeout(batch, 0);
        else { timerRef.current = null; setRunning(false); }
      } catch (failure) {
        setError(describeError(failure).message);
        setRunning(false);
      }
    };
    timerRef.current = setTimeout(batch, 0);
  }, [applySession, running, session?.resumable]);
  const continueRunning = run;
  const pause = cancelRun;

  const reset = useCallback(() => {
    cancelRun();
    const active = engineRef.current;
    if (!active) return;
    setBusy(true);
    setError(null);
    try {
      applySession(active.reset());
      setChangedAddresses([]);
      setHighlightAddress(null);
      setHistory([]);
    } catch (failure) {
      setError(describeError(failure).message);
    } finally {
      setBusy(false);
    }
  }, [applySession, cancelRun]);

  const loadSource = useCallback((next: string) => {
    cancelRun();
    setSource(next);
    setReport(null);
    setSession(null);
    setHistory([]);
    setError(null);
    setHighlightAddress(null);
    setChangedAddresses([]);
    const active = engineRef.current;
    if (active) {
      try {
        active.clearSession();
      } catch {
        // Clearing a session that does not exist is not an error worth showing.
      }
    }
    setMemory(initialMemoryWindow());
    setMemoryAddress(0);
  }, [cancelRun]);

  const goToMemory = useCallback(
    (address: number) => {
      const clamped = Math.max(0, Math.min(address, 0x0f_ffff));
      const aligned = Math.max(0, Math.min(clamped - (clamped % 16), 0x0f_fff0));
      setMemoryAddress(aligned);
      setChangedAddresses(previous => previous);
      refreshMemory(aligned);
    },
    [refreshMemory],
  );

  const pageMemory = useCallback(
    (direction: 1 | -1) => {
      goToMemory(memory.address + direction * MEMORY_WINDOW);
    },
    [goToMemory, memory.address],
  );

  const diagnostics: Diagnostic[] = report?.diagnostics ?? [];
  const runtimeFault = session?.fault ?? null;
  const canAssemble = Boolean(engine) && !busy;
  const canStep = Boolean(session?.resumable) && !busy && !running;
  const canRun = canStep;
  const canContinue = canStep;
  const canReset = Boolean(session) && !busy;

  return {
    connection,
    engine,
    source,
    setSource: loadSource,
    fileName,
    report,
    diagnostics,
    session,
    runtimeFault,
    history,
    historyLimit,
    setHistoryLimit,
    memory,
    memoryAddress,
    highlightAddress,
    changedAddresses,
    busy,
    running,
    pause,
    error,
    assemble,
    step,
    run,
    continueRunning,
    reset,
    goToMemory,
    pageMemory,
    canAssemble,
    canStep,
    canRun,
    canContinue,
    canReset,
  };
}
