//! Runtime faults raised by the interpreter.
//!
//! Faults are ordinary values, never panics. Every fault that can be tied to a
//! specific instruction carries the original source location, so the browser
//! can point at the offending line the same way it does for assembler
//! diagnostics.

use std::fmt;

use crate::diagnostics::Span;
use crate::instruction::{Mnemonic, Register};

/// A one-based source location, carried by a [`RuntimeFault`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaultLocation {
    pub line: u32,
    pub column: u32,
    pub length: u32,
}

impl FaultLocation {
    pub const fn new(line: u32, column: u32, length: u32) -> Self {
        Self {
            line,
            column,
            length,
        }
    }

    pub const fn from_span(span: Span) -> Self {
        Self::new(span.line, span.column, span.length)
    }
}

/// A recoverable execution failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeFault {
    /// `IP` does not point at the start of any assembled instruction.
    InvalidInstructionPointer {
        ip: u16,
        location: Option<FaultLocation>,
    },
    /// `IP` points into a data declaration rather than code.
    InstructionPointerInData {
        ip: u16,
        location: Option<FaultLocation>,
    },
    /// The assembler accepts this instruction, but the interpreter does not
    /// implement its runtime semantics yet.
    UnsupportedInstruction {
        mnemonic: Mnemonic,
        address: u16,
        location: Option<FaultLocation>,
    },
    /// A defensive check rejected an operand that the assembler should not
    /// have produced.
    InvalidOperand {
        address: u16,
        message: String,
        location: Option<FaultLocation>,
    },
    /// MOV and other register writes must not modify CS.
    InvalidRegisterWrite {
        register: Register,
        location: Option<FaultLocation>,
    },
    /// A runtime execution fault with an instruction location.
    ExecutionError {
        address: u16,
        kind: &'static str,
        message: String,
        location: Option<FaultLocation>,
    },
    /// The session already halted, faulted or exhausted its budget.
    ExecutionFinished,
    /// The session reached its reserved hard step limit.
    StepLimitExceeded,
}

impl RuntimeFault {
    pub(crate) fn invalid_operand(address: u16, message: impl Into<String>) -> Self {
        Self::InvalidOperand {
            address,
            message: message.into(),
            location: None,
        }
    }

    pub(crate) fn execution_error(
        address: u16,
        kind: &'static str,
        message: impl Into<String>,
    ) -> Self {
        Self::ExecutionError {
            address,
            kind,
            message: message.into(),
            location: None,
        }
    }

    /// Stable machine-readable fault name used by the JSON boundary.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::InvalidInstructionPointer { .. } => "invalid-instruction-pointer",
            Self::InstructionPointerInData { .. } => "instruction-pointer-in-data",
            Self::UnsupportedInstruction { .. } => "unsupported-instruction",
            Self::InvalidOperand { .. } => "invalid-operand",
            Self::InvalidRegisterWrite { .. } => "invalid-register-write",
            Self::ExecutionError { kind, .. } => kind,
            Self::ExecutionFinished => "execution-finished",
            Self::StepLimitExceeded => "step-limit-exceeded",
        }
    }

    /// Address the fault refers to, when it refers to one.
    pub const fn address(&self) -> Option<u16> {
        match self {
            Self::InvalidInstructionPointer { ip, .. }
            | Self::InstructionPointerInData { ip, .. } => Some(*ip),
            Self::UnsupportedInstruction { address, .. }
            | Self::InvalidOperand { address, .. }
            | Self::ExecutionError { address, .. } => Some(*address),
            Self::InvalidRegisterWrite { .. }
            | Self::ExecutionFinished
            | Self::StepLimitExceeded => None,
        }
    }

    pub const fn location(&self) -> Option<FaultLocation> {
        match self {
            Self::InvalidInstructionPointer { location, .. }
            | Self::InstructionPointerInData { location, .. }
            | Self::UnsupportedInstruction { location, .. }
            | Self::InvalidOperand { location, .. }
            | Self::InvalidRegisterWrite { location, .. }
            | Self::ExecutionError { location, .. } => *location,
            Self::ExecutionFinished | Self::StepLimitExceeded => None,
        }
    }

    /// Attach a source location unless the fault already has one.
    pub fn with_location(mut self, location: Option<FaultLocation>) -> Self {
        let slot = match &mut self {
            Self::InvalidInstructionPointer { location, .. }
            | Self::InstructionPointerInData { location, .. }
            | Self::UnsupportedInstruction { location, .. }
            | Self::InvalidOperand { location, .. }
            | Self::InvalidRegisterWrite { location, .. }
            | Self::ExecutionError { location, .. } => Some(location),
            Self::ExecutionFinished | Self::StepLimitExceeded => None,
        };
        if let Some(slot) = slot {
            if slot.is_none() {
                *slot = location;
            }
        }
        self
    }

    /// Mnemonic the fault happened in, when known.
    pub const fn mnemonic(&self) -> Option<Mnemonic> {
        match self {
            Self::UnsupportedInstruction { mnemonic, .. } => Some(*mnemonic),
            _ => None,
        }
    }

    /// Register a rejected write targeted, when known.
    pub const fn register(&self) -> Option<Register> {
        match self {
            Self::InvalidRegisterWrite { register, .. } => Some(*register),
            _ => None,
        }
    }
}

impl fmt::Display for RuntimeFault {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInstructionPointer { ip, .. } => {
                write!(formatter, "no instruction at offset {ip:#06X}")
            }
            Self::InstructionPointerInData { ip, .. } => {
                write!(formatter, "instruction pointer {ip:#06X} points into data")
            }
            Self::UnsupportedInstruction {
                mnemonic, address, ..
            } => write!(
                formatter,
                "{} at offset {address:#06X} is not executed by this interpreter yet",
                mnemonic.as_str()
            ),
            Self::InvalidOperand {
                address, message, ..
            } => write!(
                formatter,
                "invalid operand at offset {address:#06X}: {message}"
            ),
            Self::InvalidRegisterWrite { register, .. } => write!(
                formatter,
                "{} cannot be written by this instruction",
                register.name()
            ),
            Self::ExecutionError {
                address, message, ..
            } => write!(formatter, "{message} at offset {address:#06X}"),
            Self::ExecutionFinished => formatter.write_str("the execution session has finished"),
            Self::StepLimitExceeded => formatter.write_str("the execution step limit was reached"),
        }
    }
}

impl RuntimeFault {
    /// Stable one-line message shared by the UI and the tests.
    pub fn message(&self) -> String {
        self.to_string()
    }
}

impl std::error::Error for RuntimeFault {}
