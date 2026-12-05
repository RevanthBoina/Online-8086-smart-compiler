//! CPU state and machine-code instruction fetch.
use crate::decoder::{decode, DecodeError};
use crate::diagnostics::Span;
use crate::encoder::encode;
use crate::execution::StepRecord;
use crate::faults::{FaultLocation, RuntimeFault};
use crate::flags::Flags;
use crate::instruction::{AssembledInstruction, AssembledProgram, Mnemonic};
use crate::memory::Memory;
use crate::prefetch::PrefetchQueue;
use crate::registers::Registers;

pub const INITIAL_SP: u16 = 0xFFFE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuStatus {
    Ready,
    Running,
    Halted,
    Terminated,
    Faulted,
}

/// The current observable EU state and the BIU instruction queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pipeline {
    pub queue: PrefetchQueue,
    pub instruction_address: Option<u16>,
    pub instruction: Option<Mnemonic>,
    pub bytes: Vec<u8>,
    pub stage: &'static str,
}

pub struct Cpu {
    pub registers: Registers,
    pub flags: Flags,
    pub memory: Memory,
    pub ip: u16,
    pub status: CpuStatus,
    pub step_count: u64,
    pub output: String,
    pub exit_code: Option<u8>,
    pub pipeline: Pipeline,
    pub(crate) control_transfer: bool,
    program: AssembledProgram,
    initialization_fault: Option<RuntimeFault>,
    fault_location: Option<FaultLocation>,
}

impl Cpu {
    pub fn new(program: AssembledProgram) -> Self {
        let mut memory = Memory::new();
        let initialization_fault = match encode(&program) {
            Ok(image) => memory.load_encoded_image(&image, 0).err().map(|message| {
                RuntimeFault::execution_error(program.entry, "encoding-error", message)
            }),
            Err(error) => Some(
                RuntimeFault::execution_error(error.address, "encoding-error", error.message)
                    .with_location(Some(FaultLocation::from_span(error.span))),
            ),
        };
        let pipeline = Pipeline {
            queue: PrefetchQueue::new(0, program.entry),
            instruction_address: None,
            instruction: None,
            bytes: Vec::new(),
            stage: "ready",
        };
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
            pipeline,
            control_transfer: false,
            program,
            initialization_fault,
            fault_location: None,
        }
    }
    pub fn program(&self) -> &AssembledProgram {
        &self.program
    }

    fn code_contains(&self, address: u16) -> bool {
        self.program.instructions.iter().any(|i| {
            u32::from(address) >= u32::from(i.address)
                && u32::from(address) < u32::from(i.address) + i.size
        })
    }
    fn source_at(&self, address: u16) -> Option<&AssembledInstruction> {
        self.program.instructions.iter().find(|i| {
            u32::from(address) >= u32::from(i.address)
                && u32::from(address) < u32::from(i.address) + i.size
        })
    }
    fn fill_queue(&mut self) {
        while self.pipeline.queue.fetch(&self.memory) {}
    }
    fn fetch_instruction(&mut self) -> Result<(AssembledInstruction, Vec<u8>), RuntimeFault> {
        if let Some(fault) = &self.initialization_fault {
            return Err(fault.clone());
        }
        if !self.code_contains(self.ip) {
            if self.program.data.iter().any(|d| {
                u32::from(self.ip) >= u32::from(d.address)
                    && u32::from(self.ip) < u32::from(d.address) + d.size
            }) {
                return Err(RuntimeFault::InstructionPointerInData {
                    ip: self.ip,
                    location: None,
                });
            }
            return Err(RuntimeFault::InvalidInstructionPointer {
                ip: self.ip,
                location: None,
            });
        }
        if self.pipeline.queue.fetch_segment != self.registers.cs
            || self
                .pipeline
                .queue
                .entries
                .front()
                .is_some_and(|entry| entry.ip != self.ip)
        {
            self.pipeline.queue.flush(self.registers.cs, self.ip);
        }
        self.fill_queue();
        let location = self
            .source_at(self.ip)
            .map(|i| i.span)
            .unwrap_or(Span::new(0, 0, 0, 0));
        let source_text = self.source_at(self.ip).map(|i| i.text.clone());
        let mut bytes = Vec::new();
        loop {
            let offset = self.ip.wrapping_add(bytes.len() as u16);
            if !self.code_contains(offset) {
                return Err(RuntimeFault::execution_error(
                    self.ip,
                    "truncated-instruction",
                    "Instruction extends outside code",
                )
                .with_location(Some(FaultLocation::from_span(location))));
            }
            let entry = match self.pipeline.queue.consume() {
                Some(entry) => entry,
                None => {
                    self.fill_queue();
                    self.pipeline.queue.consume().ok_or_else(|| {
                        RuntimeFault::execution_error(
                            self.ip,
                            "fetch-error",
                            "Instruction queue could not refill",
                        )
                    })?
                }
            };
            bytes.push(entry.byte);
            self.fill_queue();
            match decode(&bytes, self.ip) {
                Ok(decoded) => {
                    let instruction = AssembledInstruction {
                        address: self.ip,
                        size: decoded.length as u32,
                        mnemonic: decoded.mnemonic,
                        text: source_text.unwrap_or_else(|| decoded.mnemonic.as_str().to_string()),
                        operands: decoded.operands,
                        source_values: vec![],
                        span: location,
                    };
                    return Ok((instruction, bytes));
                }
                Err(DecodeError::Truncated { .. }) if bytes.len() < 6 => {}
                Err(error) => {
                    return Err(RuntimeFault::execution_error(
                        self.ip,
                        "invalid-instruction",
                        format!("Cannot decode instruction: {error:?}"),
                    )
                    .with_location(Some(FaultLocation::from_span(location))))
                }
            }
        }
    }
    pub fn step(&mut self) -> Result<StepRecord, RuntimeFault> {
        if matches!(self.status, CpuStatus::Halted | CpuStatus::Terminated) {
            return Err(RuntimeFault::ExecutionFinished);
        }
        let pipeline_before = self.pipeline.clone();
        let (instruction, bytes) = self.fetch_instruction()?;
        self.memory.clear_changes();
        let registers_before = self.registers;
        let flags_before = self.flags;
        let ip_before = self.ip;
        let output_len_before = self.output.len();
        let exit_code_before = self.exit_code;
        self.pipeline.instruction_address = Some(ip_before);
        self.pipeline.instruction = Some(instruction.mnemonic);
        self.pipeline.bytes = bytes.clone();
        self.pipeline.stage = "executing";
        self.control_transfer = false;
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
            self.pipeline.stage = "faulted";
            return Err(fault.with_location(Some(location)));
        }
        if self.control_transfer || self.registers.cs != registers_before.cs {
            self.pipeline.queue.flush(self.registers.cs, self.ip);
        }
        self.pipeline.stage = "executed";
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
            bytes,
            pipeline_before,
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
        self.pipeline = record.pipeline_before.clone();
    }
    pub(crate) fn replace_program(&mut self, program: AssembledProgram) -> Result<(), String> {
        let image = encode(&program).map_err(|error| error.message)?;
        for instruction in &program.instructions {
            let start = usize::from(instruction.address) - usize::from(image.origin);
            for (index, byte) in image.bytes[start..start + instruction.size as usize]
                .iter()
                .enumerate()
            {
                self.memory.write_byte(
                    self.registers.cs,
                    instruction.address.wrapping_add(index as u16),
                    *byte,
                );
            }
        }
        self.memory.clear_changes();
        self.program = program;
        self.status = CpuStatus::Ready;
        self.fault_location = None;
        self.pipeline.queue.flush(self.registers.cs, self.ip);
        Ok(())
    }
    pub fn fault_location(&self) -> Option<FaultLocation> {
        self.fault_location
    }
}
