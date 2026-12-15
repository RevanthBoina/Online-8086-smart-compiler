//! CPU state and machine-code instruction fetch.

use crate::decoder::{decode, DecodeError, DecodedInstruction};
use crate::diagnostics::Span;
use crate::encoder::encode;
use crate::execution::StepRecord;
use crate::faults::{FaultLocation, RuntimeFault};
use crate::flags::Flags;
use crate::instruction::{AssembledInstruction, AssembledProgram, Mnemonic, Register};
use crate::memory::Memory;
use crate::prefetch::PrefetchQueue;
use crate::registers::Registers;

pub const INITIAL_SP: u16 = 0xFFFE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuStatus {
    Ready,
    Running,
    WaitingForInput,
    Halted,
    Terminated,
    Faulted,
}

/// DOS keyboard input service currently awaited by the CPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    CharWithEcho,
    CharWithoutEcho,
    BufferedLine,
}

impl InputKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CharWithEcho => "char-echo",
            Self::CharWithoutEcho => "char-no-echo",
            Self::BufferedLine => "buffered-line",
        }
    }
}

/// Metadata describing an active interactive DOS input request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingInput {
    pub kind: InputKind,
    pub echo: bool,
    pub max_length: usize,
    pub buffer_segment: Option<u16>,
    pub buffer_offset: Option<u16>,
    pub instruction_address: u16,
}

/// Result of attempting to advance the CPU by one instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepOutcome {
    Completed(Box<StepRecord>),
    WaitingForInput(PendingInput),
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

struct PendingStep {
    request: PendingInput,
    instruction: AssembledInstruction,
    bytes: Vec<u8>,
    registers_before: Registers,
    flags_before: Flags,
    ip_before: u16,
    output_len_before: usize,
    exit_code_before: Option<u8>,
    pipeline_before: Pipeline,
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
    pub(crate) pending_request: Option<PendingInput>,
    pending_step: Option<PendingStep>,
    unencodable_ir: bool,
    program: AssembledProgram,
    fault_location: Option<FaultLocation>,
}

impl Cpu {
    pub fn new(program: AssembledProgram) -> Self {
        let mut memory = Memory::new();
        let unencodable_ir = match encode(&program) {
            Ok(encoded) => {
                memory
                    .load_encoded_image(&encoded, 0)
                    .expect("encoded program fits within the segment");
                false
            }
            Err(_) => {
                // Fallback strictly for manually constructed, unencodable IR
                // tests (e.g. direct writes to CS or invalid base registers).
                memory.load_program(&program);
                true
            }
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
            pending_request: None,
            pending_step: None,
            unencodable_ir,
            program,
            fault_location: None,
        }
    }

    pub fn program(&self) -> &AssembledProgram {
        &self.program
    }

    pub fn pending_input(&self) -> Option<&PendingInput> {
        self.pending_step.as_ref().map(|step| &step.request)
    }

    fn source_start(&self, address: u16) -> Option<&AssembledInstruction> {
        if self.registers.cs != 0 {
            return None;
        }
        self.program
            .instructions
            .iter()
            .find(|i| i.address == address)
    }

    fn source_exact(
        &self,
        address: u16,
        decoded: &DecodedInstruction,
    ) -> Option<&AssembledInstruction> {
        self.source_start(address)
            .filter(|i| i.size == decoded.length as u32 && i.mnemonic == decoded.mnemonic)
    }

    fn fill_queue(&mut self) {
        while self.pipeline.queue.fetch(&self.memory) {}
    }

    fn fetch_instruction(
        &mut self,
    ) -> Result<(AssembledInstruction, Vec<u8>), (RuntimeFault, Vec<u8>)> {
        let misaligned = match self.pipeline.queue.entries.front() {
            Some(entry) => entry.cs != self.registers.cs || entry.ip != self.ip,
            None => {
                self.pipeline.queue.fetch_segment != self.registers.cs
                    || self.pipeline.queue.next_fetch_offset != self.ip
            }
        };
        if misaligned {
            self.pipeline.queue.flush(self.registers.cs, self.ip);
        }
        self.fill_queue();
        let mut bytes = Vec::with_capacity(6);
        loop {
            if self.pipeline.queue.entries.is_empty() {
                self.fill_queue();
            }
            let Some(entry) = self.pipeline.queue.consume() else {
                let fault = RuntimeFault::execution_error(
                    self.ip,
                    "prefetch-queue-empty",
                    "Prefetch queue could not supply instruction byte",
                );
                return Err((fault, bytes));
            };
            let offset = self.ip.wrapping_add(bytes.len() as u16);
            debug_assert_eq!(entry.cs, self.registers.cs);
            debug_assert_eq!(entry.ip, offset);
            bytes.push(entry.byte);
            self.fill_queue();
            match decode(&bytes, self.ip) {
                Ok(decoded) => {
                    let matched = self.source_exact(self.ip, &decoded);
                    let span = matched.map(|i| i.span).unwrap_or(Span::new(0, 0, 0, 0));
                    let text = matched
                        .map(|i| i.text.clone())
                        .unwrap_or_else(|| decoded.mnemonic.as_str().to_string());
                    let instruction = AssembledInstruction {
                        address: self.ip,
                        size: decoded.length as u32,
                        mnemonic: decoded.mnemonic,
                        text,
                        operands: decoded.operands,
                        source_values: vec![],
                        span,
                    };
                    return Ok((instruction, bytes));
                }
                Err(DecodeError::Truncated { .. }) if bytes.len() < 6 => {}
                Err(error) => {
                    let location = self
                        .source_start(self.ip)
                        .map(|i| FaultLocation::from_span(i.span));
                    let fault = RuntimeFault::execution_error(
                        self.ip,
                        "invalid-instruction",
                        format!("Cannot decode instruction: {error:?}"),
                    )
                    .with_location(location);
                    return Err((fault, bytes));
                }
            }
        }
    }

    pub fn step_outcome(&mut self) -> Result<StepOutcome, RuntimeFault> {
        if matches!(self.status, CpuStatus::Halted | CpuStatus::Terminated) {
            return Err(RuntimeFault::ExecutionFinished);
        }
        if self.status == CpuStatus::WaitingForInput {
            if let Some(request) = self.pending_input().cloned() {
                return Ok(StepOutcome::WaitingForInput(request));
            }
        }
        let pipeline_before = self.pipeline.clone();
        let (instruction, bytes) = if self.unencodable_ir {
            let Some(instruction) = self
                .program
                .instructions
                .iter()
                .find(|i| i.address == self.ip)
                .cloned()
            else {
                self.status = CpuStatus::Faulted;
                self.pipeline.stage = "faulted";
                return Err(RuntimeFault::InvalidInstructionPointer {
                    ip: self.ip,
                    location: None,
                });
            };
            (instruction, Vec::new())
        } else {
            match self.fetch_instruction() {
                Ok(fetched) => fetched,
                Err((fault, consumed)) => {
                    self.status = CpuStatus::Faulted;
                    self.fault_location = fault.location();
                    self.pipeline.instruction_address = Some(self.ip);
                    self.pipeline.instruction = None;
                    self.pipeline.bytes = consumed;
                    self.pipeline.stage = "faulted";
                    return Err(fault);
                }
            }
        };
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
        self.pending_request = None;
        self.fault_location = None;
        if let Err(fault) = self.execute(&instruction) {
            let location = if instruction.span.line > 0 {
                Some(FaultLocation::from_span(instruction.span))
            } else {
                None
            };
            self.registers = registers_before;
            self.flags = flags_before;
            self.ip = ip_before;
            self.output.truncate(output_len_before);
            self.exit_code = exit_code_before;
            let changes = self.memory.take_changes();
            self.memory.restore_changes(&changes);
            self.fault_location = location;
            self.status = CpuStatus::Faulted;
            self.pipeline.stage = "faulted";
            return Err(fault.with_location(location));
        }
        if let Some(request) = self.pending_request.take() {
            self.status = CpuStatus::WaitingForInput;
            self.pipeline.stage = "waiting-for-input";
            self.pending_step = Some(PendingStep {
                request: request.clone(),
                instruction,
                bytes,
                registers_before,
                flags_before,
                ip_before,
                output_len_before,
                exit_code_before,
                pipeline_before,
            });
            return Ok(StepOutcome::WaitingForInput(request));
        }
        if self.control_transfer || self.registers.cs != registers_before.cs {
            self.pipeline.queue.flush(self.registers.cs, self.ip);
        }
        self.step_count += 1;
        match self.status {
            CpuStatus::Halted => self.pipeline.stage = "halted",
            CpuStatus::Terminated => self.pipeline.stage = "terminated",
            _ => {
                self.status = CpuStatus::Running;
                self.pipeline.stage = "executed";
            }
        }
        Ok(StepOutcome::Completed(Box::new(StepRecord {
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
        })))
    }

    pub fn step(&mut self) -> Result<StepRecord, RuntimeFault> {
        match self.step_outcome()? {
            StepOutcome::Completed(record) => Ok(*record),
            StepOutcome::WaitingForInput(_) => Err(RuntimeFault::execution_error(
                self.ip,
                "waiting-for-input",
                "Execution is waiting for keyboard input",
            )),
        }
    }

    pub fn submit_input(&mut self, bytes: &[u8]) -> Result<StepRecord, RuntimeFault> {
        let Some(pending) = self.pending_step.take() else {
            return Err(RuntimeFault::execution_error(
                self.ip,
                "no-pending-input",
                "Execution is not waiting for keyboard input",
            ));
        };
        let mut output = self.output.clone();
        match pending.request.kind {
            InputKind::CharWithEcho | InputKind::CharWithoutEcho => {
                let Some(&ch) = bytes.first() else {
                    self.pending_step = Some(pending);
                    return Err(RuntimeFault::execution_error(
                        self.ip,
                        "empty-input",
                        "Expected a character input byte",
                    ));
                };
                self.memory.clear_changes();
                self.registers.write(Register::Al, u16::from(ch));
                if pending.request.echo {
                    output.push(char::from(ch));
                }
            }
            InputKind::BufferedLine => {
                let segment = pending.request.buffer_segment.unwrap_or(self.registers.ds);
                let offset = pending.request.buffer_offset.unwrap_or(self.registers.dx);
                let max_chars = pending.request.max_length;
                let mut line = Vec::with_capacity(max_chars);
                for &b in bytes {
                    if b == b'\r' || b == b'\n' || line.len() >= max_chars {
                        break;
                    }
                    line.push(b);
                }
                self.memory.clear_changes();
                self.memory
                    .write_byte(segment, offset.wrapping_add(1), line.len() as u8);
                for (index, &b) in line.iter().enumerate() {
                    self.memory.write_byte(
                        segment,
                        offset.wrapping_add(2).wrapping_add(index as u16),
                        b,
                    );
                    output.push(char::from(b));
                }
                self.memory.write_byte(
                    segment,
                    offset.wrapping_add(2).wrapping_add(line.len() as u16),
                    0x0D,
                );
                output.push('\r');
            }
        }
        self.output = output;
        self.advance(pending.instruction.size);
        self.pipeline.stage = "executed";
        self.step_count += 1;
        self.status = CpuStatus::Running;
        Ok(StepRecord {
            instruction: pending.instruction,
            address: pending.ip_before,
            ip_before: pending.ip_before,
            ip_after: self.ip,
            registers_before: pending.registers_before,
            registers_after: self.registers,
            flags_before: pending.flags_before,
            flags_after: self.flags,
            memory_changes: self.memory.take_changes(),
            output_len_before: pending.output_len_before,
            exit_code_before: pending.exit_code_before,
            source_revision: 0,
            bytes: pending.bytes,
            pipeline_before: pending.pipeline_before,
        })
    }

    pub(crate) fn cancel_pending_input(&mut self) -> bool {
        let Some(pending) = self.pending_step.take() else {
            return false;
        };
        self.pipeline = pending.pipeline_before;
        self.status = CpuStatus::Ready;
        self.fault_location = None;
        true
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
        self.pending_request = None;
        self.pending_step = None;
        self.fault_location = None;
        self.pipeline = record.pipeline_before.clone();
    }

    /// Swap in a program whose instruction text was edited.
    ///
    /// The caller guarantees that data declarations, symbol addresses and the
    /// current `IP` are unchanged, so only modified instruction bytes are
    /// patched in memory and live data bytes are preserved.
    pub(crate) fn replace_program(&mut self, program: AssembledProgram) -> Result<(), String> {
        let old_encoded = encode(&self.program).ok();
        let new_encoded = encode(&program).map_err(|error| error.message)?;
        if let Some(old) = old_encoded {
            for (old_ins, new_ins) in old.instructions.iter().zip(&new_encoded.instructions) {
                if old_ins.bytes != new_ins.bytes {
                    for (offset, byte) in new_ins.bytes.iter().enumerate() {
                        self.memory.write_raw(
                            Memory::physical(0, new_ins.address.wrapping_add(offset as u16)),
                            *byte,
                        );
                    }
                }
            }
        } else {
            self.memory
                .load_encoded_image(&new_encoded, 0)
                .map_err(str::to_string)?;
        }
        self.program = program;
        self.unencodable_ir = false;
        self.status = CpuStatus::Ready;
        self.pending_request = None;
        self.pending_step = None;
        self.fault_location = None;
        self.pipeline.queue.flush(self.registers.cs, self.ip);
        self.pipeline.stage = "ready";
        Ok(())
    }

    pub fn fault_location(&self) -> Option<FaultLocation> {
        self.fault_location
    }
}
