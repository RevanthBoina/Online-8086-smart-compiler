//! Stepwise execution sessions over an [`AssembledProgram`].
//!
//! A session is the safe, embeddable entry point for the interpreter. It keeps
//! a step budget, captures a [`StepRecord`] for every executed instruction, and
//! turns faults into ordinary values instead of panicking.
//!
//! [`AssembledProgram`]: crate::instruction::AssembledProgram

use std::fmt;

use crate::cpu::{Cpu, CpuStatus};
use crate::flags::Flags;
use crate::instruction::{AssembledInstruction, AssembledProgram, Mnemonic, Register};
use crate::memory::{Memory, MemoryChange};
use crate::registers::Registers;

/// Upper bound on one [`ExecutionSession`], independent of caller budgets.
pub const HARD_STEP_LIMIT: u32 = 1_000_000;

/// High-level state of an execution session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionStatus {
    /// No instruction has been executed yet.
    Ready,
    /// At least one instruction has executed and the program can continue.
    Running,
    /// A HLT instruction stopped execution.
    Halted,
    /// Execution stopped because of a runtime fault.
    Faulted,
    /// The requested step budget or the hard session limit was exhausted.
    StepLimitReached,
}

/// A recoverable execution failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeFault {
    /// `IP` does not point at the start of any assembled instruction.
    InvalidInstructionPointer { ip: u16 },
    /// `IP` points into a data declaration rather than code.
    InstructionPointerInData { ip: u16 },
    /// The assembler accepts this instruction, but the interpreter does not
    /// implement its runtime semantics yet.
    UnsupportedInstruction { mnemonic: Mnemonic, address: u16 },
    /// A defensive check rejected an operand that the assembler should not
    /// have produced.
    InvalidOperand { address: u16, message: String },
    /// MOV/other register writes must not modify CS.
    InvalidRegisterWrite { register: Register },
    /// The session is already halted or faulted.
    ExecutionFinished,
    /// The session reached its reserved hard step limit.
    StepLimitExceeded,
}

impl RuntimeFault {
    pub(crate) fn invalid_operand(address: u16, message: impl Into<String>) -> Self {
        Self::InvalidOperand {
            address,
            message: message.into(),
        }
    }
}

impl fmt::Display for RuntimeFault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInstructionPointer { ip } => {
                write!(formatter, "no instruction at offset {ip:#06X}")
            }
            Self::InstructionPointerInData { ip } => {
                write!(formatter, "instruction pointer {ip:#06X} points into data")
            }
            Self::UnsupportedInstruction { mnemonic, address } => write!(
                formatter,
                "{} at offset {address:#06X} is not executed by this interpreter yet",
                mnemonic.as_str()
            ),
            Self::InvalidOperand { address, message } => {
                write!(
                    formatter,
                    "invalid operand at offset {address:#06X}: {message}"
                )
            }
            Self::InvalidRegisterWrite { register } => {
                write!(
                    formatter,
                    "{} cannot be written by this instruction",
                    register.name()
                )
            }
            Self::ExecutionFinished => formatter.write_str("the execution session has finished"),
            Self::StepLimitExceeded => formatter.write_str("the execution step limit was reached"),
        }
    }
}

impl std::error::Error for RuntimeFault {}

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
}

/// A CPU plus session status, step budget and execution history.
pub struct ExecutionSession {
    cpu: Cpu,
    status: ExecutionStatus,
    fault: Option<RuntimeFault>,
    history: Vec<StepRecord>,
}

impl ExecutionSession {
    pub fn new(program: AssembledProgram) -> Self {
        Self {
            cpu: Cpu::new(program),
            status: ExecutionStatus::Ready,
            fault: None,
            history: Vec::new(),
        }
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

    pub fn history(&self) -> &[StepRecord] {
        &self.history
    }

    /// Execute exactly one instruction.
    pub fn step(&mut self) -> Result<StepRecord, RuntimeFault> {
        match self.status {
            ExecutionStatus::Halted | ExecutionStatus::StepLimitReached => {
                return Err(RuntimeFault::ExecutionFinished)
            }
            ExecutionStatus::Faulted => {
                return Err(self
                    .fault
                    .clone()
                    .unwrap_or(RuntimeFault::ExecutionFinished))
            }
            ExecutionStatus::Ready | ExecutionStatus::Running => {}
        }
        if self.cpu.step_count >= u64::from(HARD_STEP_LIMIT) {
            self.status = ExecutionStatus::StepLimitReached;
            return Err(RuntimeFault::StepLimitExceeded);
        }

        match self.cpu.step() {
            Ok(record) => {
                self.status = match self.cpu.status {
                    CpuStatus::Halted => ExecutionStatus::Halted,
                    CpuStatus::Ready | CpuStatus::Running => ExecutionStatus::Running,
                    CpuStatus::Faulted => ExecutionStatus::Faulted,
                };
                self.history.push(record.clone());
                Ok(record)
            }
            Err(fault) => {
                self.status = ExecutionStatus::Faulted;
                self.fault = Some(fault.clone());
                Err(fault)
            }
        }
    }

    /// Run until HLT, a fault, the hard limit, or `max_steps` more instructions.
    pub fn run(&mut self, max_steps: u32) -> ExecutionStatus {
        if matches!(
            self.status,
            ExecutionStatus::Halted | ExecutionStatus::Faulted | ExecutionStatus::StepLimitReached
        ) {
            return self.status;
        }

        let budget = u64::from(max_steps.min(HARD_STEP_LIMIT));
        let end = self
            .cpu
            .step_count
            .saturating_add(budget)
            .min(u64::from(HARD_STEP_LIMIT));
        if budget == 0 {
            self.status = ExecutionStatus::StepLimitReached;
            return self.status;
        }

        while self.cpu.step_count < end {
            match self.step() {
                Ok(_) => {
                    if self.status == ExecutionStatus::Halted {
                        return self.status;
                    }
                }
                Err(RuntimeFault::StepLimitExceeded) => {
                    self.status = ExecutionStatus::StepLimitReached;
                    return self.status;
                }
                Err(_) => return self.status,
            }
        }

        if self.status == ExecutionStatus::Running || self.status == ExecutionStatus::Ready {
            self.status = ExecutionStatus::StepLimitReached;
        }
        self.status
    }
}
