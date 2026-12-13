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
  return {
    address: 0,
    length: MEMORY_WINDOW,
    memorySize: 0x10_0000,
    bytes: new Array(MEMORY_WINDOW).fill(0),
  };
}

export function useCompiler() {
  const [connection, setConnection] = useState<EngineConnection>({ kind: 'loading' });
  const [source, setSource] = useState(
    () =>
      sourceFromLocation(typeof window === 'undefined' ? '' : window.location.search) ??
      DEFAULT_SOURCE,
  );
  const [assembledSource, setAssembledSource] = useState<string | null>(null);
  const [speed, setSpeedState] = useState<number>(25);
  const speedRef = useRef(25);
  const dirtyRef = useRef(false);
  const setSpeed = useCallback((value: number) => {
    speedRef.current = value;
    setSpeedState(value);
  }, []);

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
      .then((engine) => {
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
    // `generation` is deliberately mutated, not read as a dependency: bumping it
    // invalidates any batch that is still scheduled from this mount.
    const generationRef = generation;
    return () => {
      active = false;
      generationRef.current++;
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
        setChangedAddresses(changes.map((change) => change.address));
      }
    },
    [],
  );

  /**
   * True when the program has run to a normal end and its `IP` is past the last
   * instruction, so there is no checkpoint to continue from. A fault is *not*
   * one of these: the faulting instruction is still a valid boundary and can be
   * edited and re-run.
   */
  function isAtEnd(session: SessionState | null): boolean {
    return (
      session?.status === 'halted' ||
      session?.status === 'terminated' ||
      session?.status === 'step-limit-reached'
    );
  }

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
        next.lastStep && !dirtyRef.current && next.lastStep.revision === next.revision
          ? next.lastStep.line
          : null,
      );
      refreshMemory(memoryAddress, next.lastStep?.memoryChanges ?? []);
      syncHistory(next.historyLength);
    },
    [memoryAddress, refreshMemory, syncHistory],
  );

  /** Ask the session to retain a different number of step records. */
  const setHistoryLimit = useCallback(
    (limit: number) => {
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
    },
    [syncHistory],
  );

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
    if (!active || !session?.resumable || dirty) return;
    setBusy(true);
    setError(null);
    try {
      applySession(active.step());
    } catch (failure) {
      setError(describeError(failure).message);
    } finally {
      setBusy(false);
    }
  }, [applySession, dirty, session?.resumable]);

  const startBatches = useCallback(
    (active: Engine) => {
      const token = ++generation.current;
      setRunning(true);
      setError(null);
      const schedule = () => {
        const rate = speedRef.current;
        const count = Math.max(1, Math.floor(rate / 10));
        timerRef.current = setTimeout(() => batch(count), (count * 1000) / rate);
      };
      const batch = (count: number) => {
        if (token !== generation.current || engineRef.current !== active) return;
        try {
          const next = active.run(count);
          applySession(next);
          if (next.resumable) schedule();
          else {
            timerRef.current = null;
            setRunning(false);
          }
        } catch (failure) {
          setError(describeError(failure).message);
          setRunning(false);
        }
      };
      schedule();
    },
    [applySession],
  );
  const run = useCallback(() => {
    const active = engineRef.current;
    if (!active || !session?.resumable || running || dirty) return;
    startBatches(active);
  }, [dirty, running, session?.resumable, startBatches]);
  const pause = cancelRun;

  const stepBack = useCallback(() => {
    cancelRun();
    const active = engineRef.current;
    if (!active || !session?.historyLength) return;
    try {
      const changes = history.at(-1)?.memoryChanges ?? [];
      const next = active.stepBack();
      applySession(next);
      refreshMemory(memoryAddress, changes);
      setChangedAddresses(changes.map((change) => change.address));
      setError(null);
    } catch (failure) {
      setError(describeError(failure).message);
    }
  }, [applySession, cancelRun, history, memoryAddress, refreshMemory, session?.historyLength]);

  const applyChanges = useCallback(() => {
    cancelRun();
    const active = engineRef.current;
    if (!active || !session || !dirty) return;
    const atEnd = isAtEnd(session);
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
      const state = active.sessionState();
      applySession(state);
      // A halted or terminated program has no checkpoint to continue from
      // (IP is past the last instruction), so the edited code is loaded and
      // the session restarts from its entry point.
      if (atEnd) applySession(active.reset());
      else if (state.resumable) startBatches(active);
    } catch (failure) {
      setError(describeError(failure).message);
    }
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

  const loadSource = useCallback(
    (next: string) => {
      cancelRun();
      setSource(next);
      dirtyRef.current = assembledSource !== null && next !== assembledSource;
      setReport(null);
      setError(null);
      setHighlightAddress(null);
    },
    [assembledSource, cancelRun],
  );

  const goToMemory = useCallback(
    (address: number) => {
      const clamped = Math.max(0, Math.min(address, 0x0f_ffff));
      const aligned = Math.max(0, Math.min(clamped - (clamped % 16), 0x10_0000 - MEMORY_WINDOW));
      setMemoryAddress(aligned);
      setChangedAddresses((previous) => previous);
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
  const canStep = Boolean(session?.resumable) && !busy && !running && !dirty;
  const canRun = canStep;
  const canReset = Boolean(session) && !busy;

  return {
    connection,
    engine,
    source,
    dirty,
    speed,
    setSpeed,
    stepBack,
    applyChanges,
    canStepBack: Boolean(session?.historyLength) && !busy && !running,
    canApply: Boolean(session) && dirty && !busy && !running,
    applyLabel: isAtEnd(session) ? 'Apply Changes & Reset' : 'Apply Changes & Continue',
    setSource: loadSource,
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
    reset,
    goToMemory,
    pageMemory,
    canAssemble,
    canStep,
    canRun,
    canReset,
  };
}
