//! Stepwise execution sessions over an [`AssembledProgram`].
//!
//! A session is the safe, embeddable entry point for the interpreter. It keeps
//! a step budget, captures a [`StepRecord`] for every executed instruction, and
//! turns faults into ordinary values instead of panicking.
//!
//! Two limits are deliberately distinct:
//!
//! * A **bounded run** (`run(max_steps)`) is a caller request. When the budget
//!   is spent the session reports [`ExecutionStatus::Paused`] and stays fully
//!   resumable — `step()` and `continue_running()` pick up at the current `IP`.
//! * The **hard session limit** ([`HARD_STEP_LIMIT`]) is a safety net against
//!   runaway programs. Reaching it reports [`ExecutionStatus::StepLimitReached`]
//!   and ends the session.
//!
//! [`AssembledProgram`]: crate::instruction::AssembledProgram

use std::collections::VecDeque;

use crate::cpu::{Cpu, CpuStatus, PendingInput, Pipeline, StepOutcome};
pub use crate::cpu::{
    InputKind, PendingInput as PendingInputRequest, StepOutcome as ExecutionOutcome,
};
use crate::encoder::EncodingError;
use crate::faults::RuntimeFault;

pub use crate::faults::RuntimeFault as Fault;
use crate::flags::Flags;
use crate::instruction::{AssembledInstruction, AssembledProgram, SymbolInfo};
use crate::memory::{Memory, MemoryChange};
use crate::registers::Registers;

/// Upper bound on one [`ExecutionSession`], independent of caller budgets.
pub const HARD_STEP_LIMIT: u32 = 1_000_000;

/// Default number of [`StepRecord`]s a session keeps available.
pub const DEFAULT_HISTORY_LIMIT: usize = 256;

/// High-level state of an execution session.
///
/// `Paused` means "no instruction executed yet, or a bounded run finished its
/// request"; it is always resumable. `Halted`, `Faulted` and
/// `StepLimitReached` are terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionStatus {
    /// No instruction has executed yet.
    Ready,
    /// At least one instruction has executed and the program can continue.
    Running,
    /// A bounded run stopped because its requested step count was executed.
    /// The session is resumable.
    Paused,
    /// Execution paused on a DOS INT 21h keyboard input request.
    /// The session is resumable via [`ExecutionSession::submit_input`].
    WaitingForInput,
    /// A HLT instruction stopped execution.
    Halted,
    /// DOS function 4Ch terminated the program.
    Terminated,
    /// Execution stopped because of a runtime fault.
    Faulted,
    /// The reserved hard session limit was reached.
    StepLimitReached,
}

impl ExecutionStatus {
    /// True when the session cannot make progress any more.
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Halted | Self::Terminated | Self::Faulted | Self::StepLimitReached
        )
    }

    /// True when another instruction can be executed.
    pub const fn is_resumable(self) -> bool {
        matches!(
            self,
            Self::Ready | Self::Running | Self::Paused | Self::WaitingForInput
        )
    }

    /// Stable machine-readable name used by the JSON boundary.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::WaitingForInput => "waiting-for-input",
            Self::Halted => "halted",
            Self::Terminated => "terminated",
            Self::Faulted => "faulted",
            Self::StepLimitReached => "step-limit-reached",
        }
    }
}

/// Everything observable about one executed instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepRecord {
    pub instruction: AssembledInstruction,
    /// Offset of the instruction before execution (equal to `ip_before`).
    pub address: u16,
    pub ip_before: u16,
    pub ip_after: u16,
    pub registers_before: Registers,
    pub registers_after: Registers,
    pub flags_before: Flags,
    pub flags_after: Flags,
    /// Physical bytes actually changed by this instruction.
    pub memory_changes: Vec<MemoryChange>,
    pub output_len_before: usize,
    pub exit_code_before: Option<u8>,
    pub source_revision: u64,
    pub bytes: Vec<u8>,
    pub pipeline_before: Pipeline,
}

/// Registers whose value differs between two snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisterChange {
    pub register: &'static str,
    pub before: u16,
    pub after: u16,
}

/// Flags whose value differs between two snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagChange {
    pub flag: &'static str,
    pub before: bool,
    pub after: bool,
}

impl StepRecord {
    /// Register-level differences, in a stable order, always covering the
    /// 16-bit parents of any changed byte register.
    pub fn register_changes(&self) -> Vec<RegisterChange> {
        let pairs: [(&'static str, u16, u16); 12] = [
            ("AX", self.registers_before.ax, self.registers_after.ax),
            ("BX", self.registers_before.bx, self.registers_after.bx),
            ("CX", self.registers_before.cx, self.registers_after.cx),
            ("DX", self.registers_before.dx, self.registers_after.dx),
            ("SI", self.registers_before.si, self.registers_after.si),
            ("DI", self.registers_before.di, self.registers_after.di),
            ("BP", self.registers_before.bp, self.registers_after.bp),
            ("SP", self.registers_before.sp, self.registers_after.sp),
            ("CS", self.registers_before.cs, self.registers_after.cs),
            ("DS", self.registers_before.ds, self.registers_after.ds),
            ("ES", self.registers_before.es, self.registers_after.es),
            ("SS", self.registers_before.ss, self.registers_after.ss),
        ];
        pairs
            .iter()
            .filter(|(_, before, after)| before != after)
            .map(|(register, before, after)| RegisterChange {
                register,
                before: *before,
                after: *after,
            })
            .collect()
    }

    /// Flag-level differences, in CF/PF/AF/ZF/SF/OF order.
    pub fn flag_changes(&self) -> Vec<FlagChange> {
        let pairs: [(&'static str, bool, bool); 6] = [
            ("CF", self.flags_before.carry, self.flags_after.carry),
            ("PF", self.flags_before.parity, self.flags_after.parity),
            (
                "AF",
                self.flags_before.auxiliary,
                self.flags_after.auxiliary,
            ),
            ("ZF", self.flags_before.zero, self.flags_after.zero),
            ("SF", self.flags_before.sign, self.flags_after.sign),
            ("OF", self.flags_before.overflow, self.flags_after.overflow),
        ];
        pairs
            .iter()
            .filter(|(_, before, after)| before != after)
            .map(|(flag, before, after)| FlagChange {
                flag,
                before: *before,
                after: *after,
            })
            .collect()
    }
}

/// A CPU plus session status, step budget and bounded execution history.
pub struct ExecutionSession {
    cpu: Cpu,
    status: ExecutionStatus,
    fault: Option<RuntimeFault>,
    history: VecDeque<StepRecord>,
    history_limit: usize,
    dropped_history: u64,
    symbols: Vec<SymbolInfo>,
    revision: u64,
}

impl ExecutionSession {
    pub fn try_new(program: AssembledProgram) -> Result<Self, EncodingError> {
        Self::try_with_history_limit(program, DEFAULT_HISTORY_LIMIT)
    }

    /// Create a session that retains at most `history_limit` step records.
    pub fn try_with_history_limit(
        program: AssembledProgram,
        history_limit: usize,
    ) -> Result<Self, EncodingError> {
        Ok(Self {
            cpu: Cpu::try_new(program)?,
            status: ExecutionStatus::Ready,
            fault: None,
            history: VecDeque::new(),
            history_limit: history_limit.max(1),
            dropped_history: 0,
            symbols: Vec::new(),
            revision: 0,
        })
    }

    pub fn try_with_symbols(
        program: AssembledProgram,
        symbols: Vec<SymbolInfo>,
    ) -> Result<Self, EncodingError> {
        let mut session = Self::try_new(program)?;
        session.symbols = symbols;
        Ok(session)
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Rewind only within the retained history, even after a terminal state.
    /// When waiting on keyboard input, cancels the pending request without
    /// discarding the previous completed instruction.
    pub fn step_back(&mut self) -> bool {
        if self.cpu.cancel_pending_input() {
            self.fault = None;
            self.status = ExecutionStatus::Paused;
            return true;
        }
        let Some(record) = self.history.pop_back() else {
            return false;
        };
        self.cpu.restore(&record);
        self.fault = None;
        self.status = ExecutionStatus::Paused;
        true
    }

    /// Attach a new program only when all address boundaries, data and symbols
    /// remain compatible. Keeping every boundary is conservative but also makes
    /// retained and discarded history safe without an unbounded trace.
    pub fn apply_program(
        &mut self,
        program: AssembledProgram,
        symbols: Vec<SymbolInfo>,
    ) -> Result<(), String> {
        if self.status == ExecutionStatus::WaitingForInput {
            return Err("Cannot apply source changes while waiting for keyboard input".into());
        }
        let old = self.cpu.program();
        if old.origin != program.origin || old.entry != program.entry {
            return Err("Program origin or entry point changed".into());
        }
        if old.instructions.len() != program.instructions.len()
            || old
                .instructions
                .iter()
                .zip(&program.instructions)
                .any(|(a, b)| a.address != b.address || a.size != b.size)
        {
            return Err(
                "Instruction boundaries changed; preserve instruction sizes and addresses".into(),
            );
        }
        if !program
            .instructions
            .iter()
            .any(|instruction| instruction.address == self.cpu.ip)
        {
            return Err("Current IP is not an instruction boundary in the new program".into());
        }
        if old.data.len() != program.data.len()
            || old.data.iter().zip(&program.data).any(|(a, b)| {
                a.address != b.address
                    || a.size != b.size
                    || a.directive != b.directive
                    || a.values != b.values
            })
        {
            return Err("Data declarations or initial values changed".into());
        }
        let signature = |items: &[SymbolInfo]| {
            let mut result: Vec<_> = items
                .iter()
                .map(|s| (s.name.to_ascii_uppercase(), s.address, s.kind as u8, s.size))
                .collect();
            result.sort();
            result
        };
        if signature(&self.symbols) != signature(&symbols) {
            return Err("Symbol names, addresses or sizes changed".into());
        }
        self.cpu.replace_program(program)?;
        self.symbols = symbols;
        self.revision += 1;
        self.fault = None;
        self.status = ExecutionStatus::Paused;
        Ok(())
    }

    pub fn status(&self) -> ExecutionStatus {
        self.status
    }

    pub fn fault(&self) -> Option<&RuntimeFault> {
        self.fault.as_ref()
    }

    pub fn cpu(&self) -> &Cpu {
        &self.cpu
    }

    pub fn pending_input(&self) -> Option<&PendingInput> {
        self.cpu.pending_input()
    }

    pub fn registers(&self) -> &Registers {
        &self.cpu.registers
    }

    pub fn flags(&self) -> &Flags {
        &self.cpu.flags
    }

    pub fn memory(&self) -> &Memory {
        &self.cpu.memory
    }

    pub fn ip(&self) -> u16 {
        self.cpu.ip
    }

    pub fn step_count(&self) -> u64 {
        self.cpu.step_count
    }

    /// Retained step records, oldest first. Bounded by the history limit.
    pub fn history(&self) -> Vec<&StepRecord> {
        self.history.iter().collect()
    }

    /// The most recent retained step record.
    pub fn last_record(&self) -> Option<&StepRecord> {
        self.history.back()
    }

    /// Number of retained records.
    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    /// Configured retention limit.
    pub fn history_limit(&self) -> usize {
        self.history_limit
    }

    /// Change the retention limit, discarding the oldest records if needed.
    pub fn set_history_limit(&mut self, limit: usize) {
        self.history_limit = limit.max(1);
        while self.history.len() > self.history_limit {
            self.history.pop_front();
            self.dropped_history += 1;
        }
    }

    /// How many records were dropped from the front of the history buffer.
    pub fn dropped_history(&self) -> u64 {
        self.dropped_history
    }

    /// Execute at most one instruction, returning `WaitingForInput` when a
    /// DOS keyboard service pauses execution before advancing `IP`.
    pub fn step_outcome(&mut self) -> Result<StepOutcome, RuntimeFault> {
        if self.status.is_terminal() {
            return Err(match self.status {
                ExecutionStatus::Faulted => self
                    .fault
                    .clone()
                    .unwrap_or(RuntimeFault::ExecutionFinished),
                ExecutionStatus::StepLimitReached => RuntimeFault::StepLimitExceeded,
                _ => RuntimeFault::ExecutionFinished,
            });
        }
        if self.status == ExecutionStatus::WaitingForInput {
            if let Some(request) = self.cpu.pending_input().cloned() {
                return Ok(StepOutcome::WaitingForInput(request));
            }
        }
        if self.cpu.step_count >= u64::from(HARD_STEP_LIMIT) {
            self.status = ExecutionStatus::StepLimitReached;
            return Err(RuntimeFault::StepLimitExceeded);
        }

        match self.cpu.step_outcome() {
            Ok(StepOutcome::Completed(mut record)) => {
                record.source_revision = self.revision;
                self.status = match self.cpu.status {
                    CpuStatus::Halted => ExecutionStatus::Halted,
                    CpuStatus::Terminated => ExecutionStatus::Terminated,
                    CpuStatus::Faulted => ExecutionStatus::Faulted,
                    CpuStatus::WaitingForInput => ExecutionStatus::WaitingForInput,
                    CpuStatus::Ready | CpuStatus::Running => ExecutionStatus::Running,
                };
                self.push_history((*record).clone());
                Ok(StepOutcome::Completed(record))
            }
            Ok(StepOutcome::WaitingForInput(request)) => {
                self.status = ExecutionStatus::WaitingForInput;
                self.fault = None;
                Ok(StepOutcome::WaitingForInput(request))
            }
            Err(fault) => {
                let fault = fault.with_location(self.cpu.fault_location());
                self.status = ExecutionStatus::Faulted;
                self.fault = Some(fault.clone());
                Err(fault)
            }
        }
    }

    /// Execute exactly one instruction.
    pub fn step(&mut self) -> Result<StepRecord, RuntimeFault> {
        match self.step_outcome()? {
            StepOutcome::Completed(record) => Ok(*record),
            StepOutcome::WaitingForInput(_) => Err(RuntimeFault::execution_error(
                self.cpu.ip,
                "waiting-for-input",
                "Execution is waiting for keyboard input",
            )),
        }
    }

    /// Supply keyboard input to complete a pending DOS INT 21h input call.
    pub fn submit_input(&mut self, bytes: &[u8]) -> Result<StepRecord, RuntimeFault> {
        if self.status != ExecutionStatus::WaitingForInput {
            return Err(RuntimeFault::execution_error(
                self.cpu.ip,
                "no-pending-input",
                "Execution is not waiting for keyboard input",
            ));
        }
        let mut record = self.cpu.submit_input(bytes)?;
        record.source_revision = self.revision;
        self.status = ExecutionStatus::Running;
        self.fault = None;
        self.push_history(record.clone());
        Ok(record)
    }

    fn push_history(&mut self, record: StepRecord) {
        if self.history.len() == self.history_limit {
            self.history.pop_front();
            self.dropped_history += 1;
        }
        self.history.push_back(record);
    }

    /// Run at most `max_steps` instructions.
    ///
    /// Stops early on HLT, interactive input wait, a fault or the hard limit.
    /// When the caller's budget is exhausted first, the session becomes
    /// [`ExecutionStatus::Paused`] and remains resumable.
    pub fn run(&mut self, max_steps: u32) -> ExecutionStatus {
        if self.status.is_terminal() || self.status == ExecutionStatus::WaitingForInput {
            return self.status;
        }
        let budget = u64::from(max_steps.min(HARD_STEP_LIMIT));
        if budget == 0 {
            self.status = ExecutionStatus::Paused;
            return self.status;
        }

        let end = self
            .cpu
            .step_count
            .saturating_add(budget)
            .min(u64::from(HARD_STEP_LIMIT));

        while self.cpu.step_count < end {
            match self.step_outcome() {
                Ok(StepOutcome::Completed(_)) => {
                    if self.status.is_terminal() {
                        return self.status;
                    }
                }
                Ok(StepOutcome::WaitingForInput(_)) => {
                    return ExecutionStatus::WaitingForInput;
                }
                Err(RuntimeFault::StepLimitExceeded) => {
                    self.status = ExecutionStatus::StepLimitReached;
                    return self.status;
                }
                Err(_) => return self.status,
            }
        }

        // The request's budget is spent but the program has not finished.
        if self.status.is_resumable() {
            self.status = if self.cpu.step_count >= u64::from(HARD_STEP_LIMIT) {
                ExecutionStatus::StepLimitReached
            } else {
                ExecutionStatus::Paused
            };
        }
        self.status
    }

    /// Resume an interrupted run until HLT, a fault or the hard limit.
    pub fn continue_running(&mut self) -> ExecutionStatus {
        self.run(HARD_STEP_LIMIT)
    }

    /// Convenience wrapper: assemble-free reset by replacing the program.
    pub fn reset(&mut self) {
        let program = self.cpu.program().clone();
        let limit = self.history_limit;
        let symbols = self.symbols.clone();
        *self = Self::try_with_history_limit(program, limit)
            .expect("active session program remains encodable");
        self.symbols = symbols;
    }
}

impl std::fmt::Debug for ExecutionSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ExecutionSession")
            .field("status", &self.status)
            .field("ip", &self.cpu.ip)
            .field("step_count", &self.cpu.step_count)
            .field("history_len", &self.history.len())
            .field("fault", &self.fault)
            .finish()
    }
}
