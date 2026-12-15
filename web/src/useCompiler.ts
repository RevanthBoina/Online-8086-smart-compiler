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

export const SPEEDS = [1, 5, 10, 25, 50, 100, 250, 500, 1000] as const;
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
  const [assembledSource, setAssembledSource] = useState<string | null>(null);
  const [speed, setSpeedState] = useState<number>(25);
  const speedRef = useRef(25);
  const dirtyRef = useRef(false);
  const setSpeed = useCallback((value: number) => { speedRef.current = value; setSpeedState(value); }, []);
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
  const resumeAfterInputRef = useRef(false);
  const [running, setRunning] = useState(false);
  const cancelRun = useCallback(() => {
    generation.current++;
    resumeAfterInputRef.current = false;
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

  const dirty = Boolean(session) && source !== assembledSource;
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
      setHighlightAddress(
        next.lastStep && !dirtyRef.current && next.lastStep.revision === next.revision && next.lastStep.line > 0
          ? next.lastStep.line
          : null,
      );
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
        setAssembledSource(source);
        dirtyRef.current = false;
        setHighlightAddress(null);
        setChangedAddresses([]);
        setHistory([]);
        refreshMemory(memoryAddress);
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
    if (!active || !session?.resumable || session.status === 'waiting-for-input' || dirty) return;
    resumeAfterInputRef.current = false;
    setBusy(true);
    setError(null);
    try {
      applySession(active.step());
    } catch (failure) {
      setError(describeError(failure).message);
    } finally {
      setBusy(false);
    }
  }, [applySession, dirty, session?.resumable, session?.status]);

  const startBatches = useCallback((active: Engine) => {
    const token = ++generation.current;
    resumeAfterInputRef.current = false;
    setRunning(true);
    setError(null);
    const schedule = () => {
      const rate = speedRef.current;
      const count = Math.max(1, Math.floor(rate / 10));
      timerRef.current = setTimeout(() => batch(count), count * 1000 / rate);
    };
    const batch = (count: number) => {
      if (token !== generation.current || engineRef.current !== active) return;
      try {
        const next = active.run(count);
        applySession(next);
        if (next.status === 'waiting-for-input') {
          timerRef.current = null;
          resumeAfterInputRef.current = true;
          setRunning(false);
        } else if (next.resumable) schedule();
        else { timerRef.current = null; setRunning(false); }
      } catch (failure) {
        setError(describeError(failure).message);
        resumeAfterInputRef.current = false;
        setRunning(false);
      }
    };
    schedule();
  }, [applySession]);
  const run = useCallback(() => {
    const active = engineRef.current;
    if (!active || !session?.resumable || session.status === 'waiting-for-input' || running || dirty) return;
    startBatches(active);
  }, [dirty, running, session?.resumable, session?.status, startBatches]);
  const continueRunning = run;
  const pause = cancelRun;

  const submitInput = useCallback((value: string) => {
    const active = engineRef.current;
    if (!active || session?.status !== 'waiting-for-input' || dirty) return;
    const shouldResume = resumeAfterInputRef.current;
    resumeAfterInputRef.current = false;
    setBusy(true);
    setError(null);
    try {
      const next = active.submitInput(value);
      applySession(next);
      if (shouldResume && next.resumable && next.status !== 'waiting-for-input' && !dirtyRef.current) {
        startBatches(active);
      }
    } catch (failure) {
      resumeAfterInputRef.current = shouldResume;
      setError(describeError(failure).message);
    } finally {
      setBusy(false);
    }
  }, [applySession, dirty, session?.status, startBatches]);

  const stepBack = useCallback(() => {
    cancelRun();
    const active = engineRef.current;
    if (!active || (!session?.historyLength && session?.status !== 'waiting-for-input')) return;
    try {
      const changes = session.status === 'waiting-for-input' ? [] : (history.at(-1)?.memoryChanges ?? []);
      const next = active.stepBack();
      applySession(next);
      refreshMemory(memoryAddress, changes);
      setChangedAddresses(changes.map(change => change.address));
      setError(null);
    } catch (failure) { setError(describeError(failure).message); }
  }, [applySession, cancelRun, history, memoryAddress, refreshMemory, session?.historyLength, session?.status]);

  const applyChanges = useCallback(() => {
    cancelRun();
    const active = engineRef.current;
    if (!active || !session || !dirty) return;
    setError(null);
    try {
      const result = active.applySource(source);
      setReport(result.report);
      if (!result.applied) {
        if (result.compatibilityError) setError(result.compatibilityError);
        return;
      }
      setAssembledSource(source);
      dirtyRef.current = false;
      setHighlightAddress(null);
      applySession(active.sessionState());
      startBatches(active);
    } catch (failure) { setError(describeError(failure).message); }
  }, [applySession, cancelRun, dirty, session, source, startBatches]);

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
    dirtyRef.current = assembledSource !== null && next !== assembledSource;
    setReport(null);
    setError(null);
    setHighlightAddress(null);
  }, [assembledSource, cancelRun]);

  const goToMemory = useCallback(
    (address: number) => {
      const clamped = Math.max(0, Math.min(address, 0x0f_ffff));
      const aligned = Math.max(0, Math.min(clamped - (clamped % 16), 0x10_0000 - MEMORY_WINDOW));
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
  const waitingForInput = session?.status === 'waiting-for-input';
  const canAssemble = Boolean(engine) && !busy;
  const canStep = Boolean(session?.resumable) && !waitingForInput && !busy && !running && !dirty;
  const canRun = canStep;
  const canContinue = canStep;
  const canReset = Boolean(session) && !busy;
  const canSubmitInput = waitingForInput && !busy && !dirty;

  return {
    connection,
    engine,
    source,
    dirty, speed, setSpeed, stepBack, applyChanges, submitInput,
    canStepBack: (Boolean(session?.historyLength) || waitingForInput) && !busy && !running,
    canApply: Boolean(session) && dirty && !busy && !running && !waitingForInput,
    waitingForInput,
    canSubmitInput,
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
