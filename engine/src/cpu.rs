//! CPU state and the instruction-fetch loop.
//!
//! The CPU owns its register file, flags, memory, assembled program, the
//! address-to-instruction lookup used for fetch, and execution status. The
//! actual per-instruction semantics live in [`crate::execute`].

use std::collections::HashMap;

use crate::execution::StepRecord;
use crate::faults::{FaultLocation, RuntimeFault};
use crate::flags::Flags;
use crate::instruction::{AssembledInstruction, AssembledProgram};
use crate::memory::Memory;
use crate::registers::Registers;

/// Initial stack pointer used when a CPU session starts.
pub const INITIAL_SP: u16 = 0xFFFE;

/// Coarse execution state owned by the CPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuStatus {
    Ready,
    Running,
    Halted,
    Terminated,
    Faulted,
}

/// A 16-bit 8086 CPU interpreting an assembled program.
pub struct Cpu {
    pub registers: Registers,
    pub flags: Flags,
    pub memory: Memory,
    pub ip: u16,
    pub status: CpuStatus,
    pub step_count: u64,
    pub output: String,
    pub exit_code: Option<u8>,
    program: AssembledProgram,
    instruction_by_address: HashMap<u16, usize>,
    /// Source location of the most recent fault, when known.
    fault_location: Option<FaultLocation>,
}

impl Cpu {
    /// Create a CPU with zeroed segments, `SP = FFFEh`, and `IP` at the
    /// program entry point.
    pub fn new(program: AssembledProgram) -> Self {
        let mut memory = Memory::new();
        memory.load_program(&program);
        let instruction_by_address = program
            .instructions
            .iter()
            .enumerate()
            .map(|(index, instruction)| (instruction.address, index))
            .collect();
        Self {
            registers: Registers {
                sp: INITIAL_SP,
                ..Registers::default()
            },
            flags: Flags::default(),
            memory,
            ip: program.entry,
            status: CpuStatus::Ready,
            step_count: 0,
            output: String::new(),
            exit_code: None,
            program,
            instruction_by_address,
            fault_location: None,
        }
    }

    pub fn program(&self) -> &AssembledProgram {
        &self.program
    }

    /// Execute one instruction and return its before/after record.
    pub fn step(&mut self) -> Result<StepRecord, RuntimeFault> {
        if matches!(self.status, CpuStatus::Halted | CpuStatus::Terminated) {
            return Err(RuntimeFault::ExecutionFinished);
        }

        let instruction = self.fetch_instruction()?.clone();
        self.memory.clear_changes();

        let registers_before = self.registers;
        let flags_before = self.flags;
        let ip_before = self.ip;
        let output_len_before = self.output.len();
        let exit_code_before = self.exit_code;

        self.fault_location = None;
        if let Err(fault) = self.execute(&instruction) {
            let location = FaultLocation::from_span(instruction.span);
            self.registers = registers_before;
            self.flags = flags_before;
            self.ip = ip_before;
            self.output.truncate(output_len_before);
            self.exit_code = exit_code_before;
            let changes = self.memory.take_changes();
            self.memory.restore_changes(&changes);
            self.fault_location = Some(location);
            self.status = CpuStatus::Faulted;
            return Err(fault.with_location(Some(location)));
        }

        self.step_count += 1;
        if !matches!(self.status, CpuStatus::Halted | CpuStatus::Terminated) {
            self.status = CpuStatus::Running;
        }

        Ok(StepRecord {
            instruction,
            address: ip_before,
            ip_before,
            ip_after: self.ip,
            registers_before,
            registers_after: self.registers,
            flags_before,
            flags_after: self.flags,
            memory_changes: self.memory.take_changes(),
            output_len_before,
            exit_code_before,
            source_revision: 0,
        })
    }

    pub(crate) fn restore(&mut self, record: &StepRecord) {
        self.memory.restore_changes(&record.memory_changes);
        self.registers = record.registers_before;
        self.flags = record.flags_before;
        self.ip = record.ip_before;
        self.step_count = self.step_count.saturating_sub(1);
        self.output.truncate(record.output_len_before);
        self.exit_code = record.exit_code_before;
        self.status = CpuStatus::Ready;
        self.fault_location = None;
    }

    pub(crate) fn replace_program(&mut self, program: AssembledProgram) {
        self.instruction_by_address = program
            .instructions
            .iter()
            .enumerate()
            .map(|(index, instruction)| (instruction.address, index))
            .collect();
        self.program = program;
        self.status = CpuStatus::Ready;
        self.fault_location = None;
    }

    /// Source location attached to the most recent fault.
    pub fn fault_location(&self) -> Option<FaultLocation> {
        self.fault_location
    }

    fn fetch_instruction(&self) -> Result<&AssembledInstruction, RuntimeFault> {
        if let Some(index) = self.instruction_by_address.get(&self.ip) {
            return Ok(&self.program.instructions[*index]);
        }
        if self.program.data.iter().any(|data| {
            let start = u32::from(data.address);
            u32::from(self.ip) >= start && u32::from(self.ip) < start + data.size
        }) {
            return Err(RuntimeFault::InstructionPointerInData {
                ip: self.ip,
                location: None,
            });
        }
        Err(RuntimeFault::InvalidInstructionPointer {
            ip: self.ip,
            location: None,
        })
    }
}
