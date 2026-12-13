//! CPU state and machine-code instruction fetch.
//!
//! The program's flat image — code *and* data — is written into the 1 MiB
//! memory when the CPU is constructed, so the Memory panel, the prefetch queue
//! and the decoder all read the same bytes. Execution then works the way the
//! hardware does:
//!
//! 1. `IP` must name the first byte of a known instruction. Anything else faults.
//! 2. The BIU queue is filled from memory, two bytes at a time.
//! 3. An instruction is decoded from the queued bytes, and exactly the consumed
//!    bytes leave the queue.
//! 4. The interpreter executes the *decoded* instruction.
//!
//! Because the queue is already full before an instruction executes, a write
//! performed by that instruction cannot change bytes the BIU has already
//! fetched: self-modifying code takes effect on a later fetch, not on the
//! instruction currently executing. That is the real 8086 behaviour, and it
//! keeps the step record (`bytes`) equal to the bytes that actually executed.

use crate::decoder::{decode, DecodeError, DecodedInstruction};
use crate::diagnostics::Span;
use crate::encoder::{encode, EncodedProgram, EncodingError};
use crate::execution::StepRecord;
use crate::faults::{FaultLocation, RuntimeFault};
use crate::flags::Flags;
use crate::instruction::{AssembledInstruction, AssembledProgram, Mnemonic, SourceValue};
use crate::memory::Memory;
use crate::prefetch::{PrefetchQueue, QUEUE_CAPACITY};
use crate::registers::Registers;

pub const INITIAL_SP: u16 = 0xFFFE;

/// Longest 8086 instruction, in bytes. A decode that still needs more than this
/// is reported as an invalid instruction instead of reading indefinitely.
const MAX_INSTRUCTION_BYTES: usize = 6;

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

/// Assembler information that is not recoverable from the machine code alone.
#[derive(Debug, Clone, PartialEq, Eq)]
struct InstructionMeta {
    /// Source span of the instruction that laid out these bytes.
    span: Span,
    /// Original source text, preserved for history and diagnostics.
    text: String,
    /// Literal values shown by the value inspector.
    source_values: Vec<SourceValue>,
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
    /// The bytes that were loaded into memory, with their addresses.
    image: EncodedProgram,
    /// Parallel to `image.instructions`.
    meta: Vec<InstructionMeta>,
    fault_location: Option<FaultLocation>,
    /// Set by `compose` when the fetched bytes differ from the assembled image.
    patched: bool,
}

impl Cpu {
    /// Build a CPU from a program whose encoding is known to be valid.
    ///
    /// # Panics
    /// Panics when a program that assembled cleanly cannot be encoded. That is
    /// an internal invariant: use [`Cpu::try_new`] to handle it as a value.
    pub fn new(program: AssembledProgram) -> Self {
        Self::try_new(program).expect("an assembled program must produce a machine image")
    }

    /// Build a CPU and load the whole program image into memory.
    pub fn try_new(program: AssembledProgram) -> Result<Self, EncodingError> {
        let image = encode(&program)?;
        let mut memory = Memory::new();
        memory.load_encoded_image(&image).map_err(|message| EncodingError {
            address: image.origin,
            span: Span::new(0, 1, 1, 0),
            message: message.to_string(),
        })?;
        let meta = program
            .instructions
            .iter()
            .map(|instruction| InstructionMeta {
                span: instruction.span,
                text: instruction.text.clone(),
                source_values: instruction.source_values.clone(),
            })
            .collect();
        let pipeline = Pipeline {
            queue: PrefetchQueue::new(0, program.entry),
            instruction_address: None,
            instruction: None,
            bytes: Vec::new(),
            stage: "ready",
        };
        Ok(Self {
            registers: Registers { sp: INITIAL_SP, ..Registers::default() },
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
            image,
            meta,
            fault_location: None,
            patched: false,
        })
    }

    pub fn program(&self) -> &AssembledProgram {
        &self.program
    }

    /// The loaded machine-code image, for the Machine panel and tests.
    pub fn image(&self) -> &EncodedProgram {
        &self.image
    }

    fn instruction_index(&self, address: u16) -> Option<usize> {
        self.image.instructions.iter().position(|instruction| instruction.address == address)
    }

    fn in_data(&self, address: u16) -> bool {
        self.program.data.iter().any(|declaration| {
            u32::from(address) >= u32::from(declaration.address)
                && u32::from(address) < u32::from(declaration.address) + declaration.size
        })
    }

    /// Why `address` cannot begin an instruction.
    fn boundary_fault(&self, address: u16) -> RuntimeFault {
        // Past the end of the loaded image nothing was ever part of the
        // program, so the pointer does not name any instruction at all.
        let image_end = u32::from(self.image.origin) + self.image.bytes.len() as u32;
        if u32::from(address) >= image_end {
            return RuntimeFault::InvalidInstructionPointer { ip: address, location: None };
        }
        if self.in_data(address) {
            return RuntimeFault::InstructionPointerInData { ip: address, location: None };
        }
        // Inside an instruction but not at its first byte: the 8086 would
        // happily decode whatever byte follows, but this interpreter requires a
        // real instruction start, so it reports the jump instead of running a
        // different instruction from the middle of the intended one.
        if let Some(instruction) = self.image.instructions.iter().find(|instruction| {
            u32::from(address) > u32::from(instruction.address)
                && u32::from(address)
                    < u32::from(instruction.address) + instruction.bytes.len() as u32
        }) {
            return RuntimeFault::execution_error(
                address,
                "misaligned-instruction-pointer",
                format!(
                    "{address:#06X} is inside the instruction at {:#06X}; \
                     control flow must target an instruction boundary",
                    instruction.address
                ),
            );
        }
        RuntimeFault::InvalidInstructionPointer { ip: address, location: None }
    }

    fn fill_queue(&mut self) {
        while self.pipeline.queue.fetch(&self.memory) {}
    }

    /// Byte `index` of the instruction being fetched, counting from `IP`.
    fn fetch_byte(&mut self, ip: u16, index: usize) -> u8 {
        while self.pipeline.queue.entries.len() <= index {
            if !self.pipeline.queue.fetch(&self.memory) {
                break;
            }
        }
        match self.pipeline.queue.entries.get(index) {
            Some(entry) => entry.byte,
            // A full queue with an odd start can hold five bytes; a six-byte
            // instruction then completes from memory rather than the queue.
            None => {
                let offset = ip.wrapping_add(index as u16);
                self.memory.read_byte(self.registers.cs, offset)
            }
        }
    }

    fn fetch_instruction(&mut self) -> Result<(AssembledInstruction, Vec<u8>), RuntimeFault> {
        let ip = self.ip;
        let Some(index) = self.instruction_index(ip) else {
            return Err(self.boundary_fault(ip));
        };
        // The queue is only reusable when it holds the bytes at `IP`. An empty
        // queue (nothing fetched yet, or everything consumed) is stale by
        // definition and must be refilled from `IP` instead of the old cursor.
        let queue_matches = self
            .pipeline
            .queue
            .entries
            .front()
            .is_some_and(|entry| entry.cs == self.registers.cs && entry.ip == ip);
        if !queue_matches {
            self.pipeline.queue.flush(self.registers.cs, ip);
        }
        self.fill_queue();

        // The code region and the end of the loaded image. Reaching a data
        // range from code is not a malformed encoding: the instruction runs into
        // program data and is reported as such.
        let code_start = u32::from(self.image.origin);
        let code_end = code_start + self.image.code_size;
        let image_end = code_start + self.image.bytes.len() as u32;
        self.patched = false;
        let mut bytes = Vec::with_capacity(MAX_INSTRUCTION_BYTES);
        let decoded = loop {
            if bytes.len() >= MAX_INSTRUCTION_BYTES {
                return Err(RuntimeFault::execution_error(
                    ip,
                    "invalid-instruction",
                    "instruction is longer than the 8086 maximum of six bytes",
                ));
            }
            let byte = self.fetch_byte(ip, bytes.len());
            bytes.push(byte);
            match decode(&bytes, ip) {
                Ok(decoded) => break decoded,
                Err(DecodeError::Truncated { .. }) => {
                    // An instruction may not run past the code it belongs to:
                    // either it reaches declared data or the end of the image.
                    let offset = u32::from(ip) + bytes.len() as u32 - 1;
                    if offset >= code_end {
                        if offset < image_end {
                            return Err(RuntimeFault::InstructionPointerInData {
                                ip,
                                location: None,
                            });
                        }
                        return Err(RuntimeFault::execution_error(
                            ip,
                            "truncated-instruction",
                            format!("the instruction at {ip:#06X} runs past the end of the program"),
                        ));
                    }
                    continue;
                }
                Err(error) => {
                    return Err(RuntimeFault::execution_error(
                        ip,
                        "invalid-instruction",
                        format!("cannot decode instruction: {error:?}"),
                    ))
                }
            }
        };
        // Consume exactly the instruction, leaving later bytes queued: those
        // were fetched before the executed instruction could write memory.
        for _ in 0..decoded.length {
            self.pipeline.queue.consume();
        }
        bytes.truncate(decoded.length);
        let instruction = self.compose(index, ip, decoded, bytes.clone());
        Ok((instruction, bytes))
    }

    /// Combine the decoded machine code with the assembler's source metadata.
    ///
    /// If self-modifying code changed the bytes, the decoded mnemonic and
    /// operands win; the source text is kept only as the line the bytes came
    /// from, which is what a history entry should point at.
    fn compose(
        &mut self,
        index: usize,
        ip: u16,
        decoded: DecodedInstruction,
        bytes: Vec<u8>,
    ) -> AssembledInstruction {
        // The flag describes the fetch that produced `decoded`; it compares the
        // freshly fetched bytes with the image the assembler laid out here.
        self.patched = self.image.instructions[index].mnemonic != decoded.mnemonic
            || self.image.instructions[index].bytes != bytes;
        let meta = self.meta[index].clone();
        AssembledInstruction {
            address: ip,
            size: decoded.length as u32,
            mnemonic: decoded.mnemonic,
            text: meta.text,
            operands: decoded.operands,
            source_values: meta.source_values,
            span: meta.span,
            encoded: Vec::new(),
        }
        .with_bytes(bytes)
    }

    pub fn step(&mut self) -> Result<StepRecord, RuntimeFault> {
        if matches!(self.status, CpuStatus::Halted | CpuStatus::Terminated) {
            return Err(RuntimeFault::ExecutionFinished);
        }
        let pipeline_before = self.pipeline.clone();
        // A fetch fault (misaligned IP, IP inside data, IP outside the program)
        // is as terminal for the CPU as an execution fault.
        let (instruction, bytes) = match self.fetch_instruction() {
            Ok(fetched) => fetched,
            Err(fault) => {
                self.status = CpuStatus::Faulted;
                self.pipeline.stage = "faulted";
                return Err(fault);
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
            prefetched: self.patched,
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

    /// Swap in a program whose instruction text was edited.
    ///
    /// The caller guarantees that origin, entry, instruction boundaries, data
    /// declarations and symbols are unchanged, so the live RAM is a valid
    /// checkpoint. Patching code is a program-load operation: the new
    /// instruction bytes are written into memory, but declared data is left
    /// exactly as the running program left it, and the queue is refilled from
    /// the new bytes.
    pub(crate) fn replace_program(
        &mut self,
        program: AssembledProgram,
    ) -> Result<(), EncodingError> {
        // A program that assembled cleanly encodes; an encoding failure here
        // means the encoder and the layout disagree, which is a compiler bug.
        let image = encode(&program)?;
        self.memory.load_code_bytes(&image, self.registers.cs).map_err(|message| {
            EncodingError {
                address: image.origin,
                span: Span::new(0, 1, 1, 0),
                message: message.to_string(),
            }
        })?;
        self.meta = program
            .instructions
            .iter()
            .map(|instruction| InstructionMeta {
                span: instruction.span,
                text: instruction.text.clone(),
                source_values: instruction.source_values.clone(),
            })
            .collect();
        self.image = image;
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

/// Keep `QUEUE_CAPACITY` used even when the constant is only referenced by the
/// prefetch module's own tests.
const _: usize = QUEUE_CAPACITY;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembler::assemble;

    fn cpu(source: &str) -> Cpu {
        let result = assemble(source);
        assert!(result.succeeded(), "{:?}", result.diagnostics);
        Cpu::new(result.program.unwrap())
    }

    #[test]
    fn code_bytes_are_present_in_memory() {
        let cpu = cpu("MOV AX, 1234h\nHLT");
        assert_eq!(cpu.memory.read_byte(0, 0), 0xb8);
        assert_eq!(cpu.memory.read_byte(0, 1), 0x34);
        assert_eq!(cpu.memory.read_byte(0, 2), 0x12);
        assert_eq!(cpu.memory.read_byte(0, 3), 0xf4);
    }

    #[test]
    fn the_fetch_reports_the_real_instruction_bytes() {
        let mut cpu = cpu("MOV AX, 1234h\nHLT");
        let record = cpu.step().expect("first step");
        assert_eq!(record.bytes, vec![0xb8, 0x34, 0x12]);
        assert_eq!(record.instruction.mnemonic, Mnemonic::Mov);
        assert_eq!(cpu.registers.ax, 0x1234);
    }

    #[test]
    fn jumping_into_an_instruction_faults() {
        let mut cpu = cpu("MOV AX, 1234h\nHLT");
        cpu.ip = 1;
        let fault = cpu.step().expect_err("misaligned fetch must fault");
        assert_eq!(fault.kind(), "misaligned-instruction-pointer");
        assert_eq!(cpu.status, CpuStatus::Faulted);
    }

    #[test]
    fn an_address_past_the_loaded_image_is_not_an_instruction() {
        // Nothing is invented from the zeroed bytes after the program: an IP
        // that no instruction starts at is reported as such.
        let mut cpu = cpu("NOP\nHLT");
        cpu.ip = 0x40;
        let fault = cpu.step().expect_err("nothing is loaded at 0x40");
        assert_eq!(fault.kind(), "invalid-instruction-pointer");
        assert_eq!(cpu.status, CpuStatus::Faulted);
    }

    #[test]
    fn self_modifying_code_sees_the_prefetch_window() {
        // The BIU holds up to six bytes, so what the store changes decides
        // whether the next instruction runs the old bytes or the new ones.

        // The immediate of `patch: MOV AL, 1` at offset 6 is outside the six
        // bytes fetched for the store, so it is read after the write: AL = 9.
        let mut late = cpu("MOV BYTE PTR [patch+1], 9\npatch: MOV AL, 1\nHLT");
        late.step().expect("store");
        assert_eq!(late.memory.read_byte(0, 6), 9);
        late.step().expect("patched instruction");
        assert_eq!(late.registers.ax, 9);

        // The opcode at offset 5 was already queued, so rewriting it with the
        // same-length `MOV CL, imm8` does not change the instruction in flight.
        let mut early = cpu("MOV BYTE PTR [patch], 0B1h\npatch: MOV AL, 1\nHLT");
        early.step().expect("store");
        assert_eq!(early.memory.read_byte(0, 5), 0xb1);
        early.step().expect("prefetched instruction");
        assert_eq!(early.registers.ax, 1);
        assert_eq!(early.registers.cx, 0);

        // A fresh fetch of the same address decodes the patched opcode.
        early.ip = 5;
        early.pipeline.queue.flush(0, 5);
        early.step().expect("re-fetch");
        assert_eq!(early.registers.cx & 0xff, 1);
    }
}
