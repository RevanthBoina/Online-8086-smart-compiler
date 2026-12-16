//! Stable JSON interchange types for the WebAssembly boundary.
//!
//! These structs are the only contract the browser sees. They are plain data
//! and are serialised by hand (see [`crate::wasm`]) so the crate keeps its
//! no-third-party-dependency rule while still validating every field name.
//!
//! All numbers are emitted as numbers. The UI formats them; nothing here
//! assumes hexadecimal formatting.

use crate::assembler::{AssemblyResult, ORIGIN};
use crate::cpu::{PendingInput, Pipeline};
use crate::diagnostics::Diagnostic;
use crate::execution::{ExecutionSession, ExecutionStatus, StepRecord};
use crate::faults::{FaultLocation, RuntimeFault};
use crate::flags::Flags;
use crate::instruction::{AssembledProgram, Mnemonic, Register};
use crate::memory::{MemoryChange, ADDRESS_MASK, MEMORY_SIZE};
use crate::prefetch::{PipelineEvent, QueueEntry, QUEUE_CAPACITY};
use crate::registers::Registers;

/// JSON writer used by [`crate::wasm`].
///
/// The crate has no third-party dependencies, so a small, well-tested writer
/// lives here instead of pulling in `serde`.
#[derive(Debug, Default)]
pub struct JsonWriter {
    buffer: String,
}

impl JsonWriter {
    pub fn new() -> Self {
        Self {
            buffer: String::with_capacity(512),
        }
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buffer: String::with_capacity(capacity),
        }
    }

    pub fn finish(self) -> String {
        self.buffer
    }

    pub fn as_str(&self) -> &str {
        &self.buffer
    }

    pub fn raw(&mut self, text: &str) -> &mut Self {
        self.buffer.push_str(text);
        self
    }

    pub fn string(&mut self, value: &str) -> &mut Self {
        self.buffer.push('"');
        for character in value.chars() {
            match character {
                '"' => self.buffer.push_str("\\\""),
                '\\' => self.buffer.push_str("\\\\"),
                '\n' => self.buffer.push_str("\\n"),
                '\r' => self.buffer.push_str("\\r"),
                '\t' => self.buffer.push_str("\\t"),
                character if (character as u32) < 0x20 => {
                    self.buffer
                        .push_str(&format!("\\u{:04x}", character as u32));
                }
                character => self.buffer.push(character),
            }
        }
        self.buffer.push('"');
        self
    }

    pub fn number(&mut self, value: impl std::fmt::Display) -> &mut Self {
        self.buffer.push_str(&value.to_string());
        self
    }

    pub fn boolean(&mut self, value: bool) -> &mut Self {
        self.buffer.push_str(if value { "true" } else { "false" });
        self
    }

    /// Emit `"key":` (no trailing space) so callers can chain a value.
    pub fn key(&mut self, key: &str) -> &mut Self {
        self.string(key).raw(":")
    }
}

/// Register numbers, indexed so the browser can render byte halves.
pub fn register_snapshot(registers: &Registers) -> String {
    let mut json = JsonWriter::with_capacity(320);
    json.raw("{");
    json.key("ax").number(registers.ax).raw(",");
    json.key("bx").number(registers.bx).raw(",");
    json.key("cx").number(registers.cx).raw(",");
    json.key("dx").number(registers.dx).raw(",");
    json.key("si").number(registers.si).raw(",");
    json.key("di").number(registers.di).raw(",");
    json.key("bp").number(registers.bp).raw(",");
    json.key("sp").number(registers.sp).raw(",");
    json.key("cs").number(registers.cs).raw(",");
    json.key("ds").number(registers.ds).raw(",");
    json.key("es").number(registers.es).raw(",");
    json.key("ss").number(registers.ss).raw(",");
    json.key("ah").number(registers.read(Register::Ah)).raw(",");
    json.key("al").number(registers.read(Register::Al)).raw(",");
    json.key("bh").number(registers.read(Register::Bh)).raw(",");
    json.key("bl").number(registers.read(Register::Bl)).raw(",");
    json.key("ch").number(registers.read(Register::Ch)).raw(",");
    json.key("cl").number(registers.read(Register::Cl)).raw(",");
    json.key("dh").number(registers.read(Register::Dh)).raw(",");
    json.key("dl").number(registers.read(Register::Dl));
    json.raw("}");
    json.finish()
}

/// `{"carry":false,...}` with the 8086 flag names as keys.
pub fn flag_snapshot(flags: &Flags) -> String {
    let mut json = JsonWriter::with_capacity(192);
    json.raw("{");
    json.key("cf").boolean(flags.carry).raw(",");
    json.key("pf").boolean(flags.parity).raw(",");
    json.key("af").boolean(flags.auxiliary).raw(",");
    json.key("zf").boolean(flags.zero).raw(",");
    json.key("sf").boolean(flags.sign).raw(",");
    json.key("of").boolean(flags.overflow).raw(",");
    json.key("if").boolean(flags.interrupt).raw(",");
    json.key("df").boolean(flags.direction).raw(",");
    json.key("tf").boolean(flags.trap);
    json.raw("}");
    json.finish()
}

fn write_location(json: &mut JsonWriter, location: Option<FaultLocation>) {
    match location {
        Some(location) => {
            json.raw("{");
            json.key("line").number(location.line).raw(",");
            json.key("column").number(location.column).raw(",");
            json.key("length").number(location.length);
            json.raw("}");
        }
        None => {
            json.raw("null");
        }
    }
}

/// Serialise a runtime fault into the stable UI shape.
pub fn fault_json(fault: &RuntimeFault) -> String {
    let mut json = JsonWriter::with_capacity(256);
    json.raw("{");
    json.key("kind").string(fault.kind()).raw(",");
    json.key("message").string(&fault.message()).raw(",");
    match fault.address() {
        Some(address) => {
            json.key("address").number(address);
        }
        None => {
            json.key("address").raw("null");
        }
    }
    json.raw(",");
    json.key("line");
    write_location(&mut json, fault.location());
    json.raw(",");
    match fault.mnemonic() {
        Some(mnemonic) => {
            json.key("mnemonic").string(mnemonic.as_str());
        }
        None => {
            json.key("mnemonic").raw("null");
        }
    }
    json.raw(",");
    match fault.register() {
        Some(register) => {
            json.key("register").string(register.name());
        }
        None => {
            json.key("register").raw("null");
        }
    }
    json.raw("}");
    json.finish()
}

fn write_memory_changes(json: &mut JsonWriter, changes: &[MemoryChange]) {
    json.raw("[");
    for (index, change) in changes.iter().enumerate() {
        if index > 0 {
            json.raw(",");
        }
        json.raw("{");
        json.key("address").number(change.address).raw(",");
        json.key("before").number(change.before).raw(",");
        json.key("after").number(change.after);
        json.raw("}");
    }
    json.raw("]");
}

/// Serialise one step record, including derived change lists for the UI.
pub fn step_json(record: &StepRecord) -> String {
    let mut json = JsonWriter::with_capacity(1024);
    json.raw("{");
    json.key("address").number(record.address).raw(",");
    json.key("ipBefore").number(record.ip_before).raw(",");
    json.key("ipAfter").number(record.ip_after).raw(",");
    json.key("mnemonic")
        .string(record.instruction.mnemonic.as_str())
        .raw(",");
    json.key("revision").number(record.source_revision).raw(",");
    json.key("text").string(&record.instruction.text).raw(",");
    json.key("size").number(record.instruction.size).raw(",");
    json.key("line")
        .number(record.instruction.span.line)
        .raw(",");
    json.key("column")
        .number(record.instruction.span.column)
        .raw(",");
    json.key("registersBefore")
        .raw(&register_snapshot(&record.registers_before))
        .raw(",");
    json.key("registersAfter")
        .raw(&register_snapshot(&record.registers_after))
        .raw(",");
    json.key("flagsBefore")
        .raw(&flag_snapshot(&record.flags_before))
        .raw(",");
    json.key("flagsAfter")
        .raw(&flag_snapshot(&record.flags_after))
        .raw(",");

    json.key("registerChanges").raw("[");
    for (index, change) in record.register_changes().iter().enumerate() {
        if index > 0 {
            json.raw(",");
        }
        json.raw("{");
        json.key("register").string(change.register).raw(",");
        json.key("before").number(change.before).raw(",");
        json.key("after").number(change.after);
        json.raw("}");
    }
    json.raw("],");

    json.key("flagChanges").raw("[");
    for (index, change) in record.flag_changes().iter().enumerate() {
        if index > 0 {
            json.raw(",");
        }
        json.raw("{");
        json.key("flag").string(change.flag).raw(",");
        json.key("before").boolean(change.before).raw(",");
        json.key("after").boolean(change.after);
        json.raw("}");
    }
    json.raw("],");

    json.key("memoryChanges");
    write_memory_changes(&mut json, &record.memory_changes);
    json.raw("}");
    json.finish()
}

/// Serialise a source span.
pub fn location_json(line: u32, column: u32, length: u32) -> String {
    let mut json = JsonWriter::with_capacity(64);
    json.raw("{");
    json.key("line").number(line).raw(",");
    json.key("column").number(column).raw(",");
    json.key("length").number(length);
    json.raw("}");
    json.finish()
}

fn write_byte_array(json: &mut JsonWriter, bytes: &[u8]) {
    json.raw("[");
    for (index, byte) in bytes.iter().enumerate() {
        if index > 0 {
            json.raw(",");
        }
        json.number(*byte);
    }
    json.raw("]");
}

fn write_queue_entry(json: &mut JsonWriter, entry: &QueueEntry) {
    json.raw("{");
    json.key("cs").number(entry.cs).raw(",");
    json.key("ip").number(entry.ip).raw(",");
    json.key("physicalAddress")
        .number(entry.physical_address)
        .raw(",");
    json.key("byte").number(entry.byte);
    json.raw("}");
}

fn write_pipeline_event(json: &mut JsonWriter, event: &PipelineEvent) {
    json.raw("{");
    match event {
        PipelineEvent::Fetch(fetch) => {
            json.key("type").string("fetch").raw(",");
            json.key("cs").number(fetch.cs).raw(",");
            json.key("offset").number(fetch.offset).raw(",");
            json.key("bytes");
            write_byte_array(json, &fetch.bytes);
        }
        PipelineEvent::Consume(entry) => {
            json.key("type").string("consume").raw(",");
            json.key("cs").number(entry.cs).raw(",");
            json.key("ip").number(entry.ip).raw(",");
            json.key("physicalAddress")
                .number(entry.physical_address)
                .raw(",");
            json.key("byte").number(entry.byte);
        }
        PipelineEvent::Flush(flush) => {
            json.key("type").string("flush").raw(",");
            json.key("cs").number(flush.cs).raw(",");
            json.key("target").number(flush.target).raw(",");
            json.key("discarded").number(flush.discarded);
        }
    }
    json.raw("}");
}

/// Serialise the observable BIU/EU pipeline and six-byte prefetch queue state.
pub fn pipeline_json(pipeline: &Pipeline) -> String {
    let queue = &pipeline.queue;
    let mut json = JsonWriter::with_capacity(512);
    json.raw("{");
    json.key("stage").string(pipeline.stage).raw(",");
    json.key("instructionAddress");
    match pipeline.instruction_address {
        Some(address) => {
            json.number(address);
        }
        None => {
            json.raw("null");
        }
    }
    json.raw(",");
    json.key("instruction");
    match pipeline.instruction {
        Some(mnemonic) => {
            json.string(mnemonic.as_str());
        }
        None => {
            json.raw("null");
        }
    }
    json.raw(",");
    json.key("bytes");
    write_byte_array(&mut json, &pipeline.bytes);
    json.raw(",");
    json.key("queue").raw("{");
    json.key("capacity").number(QUEUE_CAPACITY).raw(",");
    json.key("length").number(queue.entries.len()).raw(",");
    json.key("fetchSegment")
        .number(queue.fetch_segment)
        .raw(",");
    json.key("nextFetchOffset")
        .number(queue.next_fetch_offset)
        .raw(",");
    json.key("fetchCount").number(queue.fetch_count).raw(",");
    json.key("fetchedBytes")
        .number(queue.fetched_bytes)
        .raw(",");
    json.key("consumedBytes")
        .number(queue.consumed_bytes)
        .raw(",");
    json.key("flushCount").number(queue.flush_count).raw(",");
    json.key("emptyWaitCount")
        .number(queue.empty_wait_count)
        .raw(",");
    json.key("entries").raw("[");
    for (index, entry) in queue.entries.iter().enumerate() {
        if index > 0 {
            json.raw(",");
        }
        write_queue_entry(&mut json, entry);
    }
    json.raw("],");
    json.key("lastFetch");
    match &queue.last_fetch {
        Some(event) => {
            json.raw("{");
            json.key("cs").number(event.cs).raw(",");
            json.key("offset").number(event.offset).raw(",");
            json.key("bytes");
            write_byte_array(&mut json, &event.bytes);
            json.raw("}");
        }
        None => {
            json.raw("null");
        }
    }
    json.raw(",");
    json.key("lastFlush");
    match &queue.last_flush {
        Some(event) => {
            json.raw("{");
            json.key("cs").number(event.cs).raw(",");
            json.key("target").number(event.target).raw(",");
            json.key("discarded").number(event.discarded);
            json.raw("}");
        }
        None => {
            json.raw("null");
        }
    }
    json.raw(",");
    json.key("lastConsumed");
    match &queue.last_consumed {
        Some(entry) => write_queue_entry(&mut json, entry),
        None => {
            json.raw("null");
        }
    }
    json.raw(",");
    json.key("events").raw("[");
    for (index, event) in queue.events.iter().enumerate() {
        if index > 0 {
            json.raw(",");
        }
        write_pipeline_event(&mut json, event);
    }
    json.raw("]");
    json.raw("}}");
    json.finish()
}

/// Serialise a pending DOS interactive keyboard input request.
pub fn pending_input_json(input: &PendingInput) -> String {
    let mut json = JsonWriter::with_capacity(192);
    json.raw("{");
    json.key("kind").string(input.kind.as_str()).raw(",");
    json.key("echo").boolean(input.echo).raw(",");
    json.key("maxLength").number(input.max_length).raw(",");
    json.key("bufferSegment");
    match input.buffer_segment {
        Some(segment) => {
            json.number(segment);
        }
        None => {
            json.raw("null");
        }
    }
    json.raw(",");
    json.key("bufferOffset");
    match input.buffer_offset {
        Some(offset) => {
            json.number(offset);
        }
        None => {
            json.raw("null");
        }
    }
    json.raw(",");
    json.key("instructionAddress")
        .number(input.instruction_address)
        .raw(",");
    json.key("initialBytes");
    write_byte_array(&mut json, &input.initial_bytes);
    json.raw("}");
    json.finish()
}

/// Serialise the full state of a session. Bounded by construction: only the
/// retained history window is emitted.
pub fn session_json(session: &ExecutionSession) -> String {
    let mut json = JsonWriter::with_capacity(4096);
    json.raw("{");
    json.key("status")
        .string(session.status().as_str())
        .raw(",");
    json.key("revision").number(session.revision()).raw(",");
    json.key("ip").number(session.ip()).raw(",");
    json.key("stepCount").number(session.step_count()).raw(",");
    json.key("resumable")
        .boolean(session.status().is_resumable())
        .raw(",");
    json.key("halted")
        .boolean(session.status() == ExecutionStatus::Halted)
        .raw(",");
    json.key("output").string(&session.cpu().output).raw(",");
    json.key("terminated")
        .boolean(session.status() == ExecutionStatus::Terminated)
        .raw(",");
    json.key("exitCode");
    match session.cpu().exit_code {
        Some(code) => {
            json.number(code);
        }
        None => {
            json.raw("null");
        }
    }
    json.raw(",");
    json.key("registers")
        .raw(&register_snapshot(session.registers()))
        .raw(",");
    json.key("flags")
        .raw(&flag_snapshot(session.flags()))
        .raw(",");
    json.key("fault");
    match session.fault() {
        Some(fault) => {
            json.raw(&fault_json(fault));
        }
        None => {
            json.raw("null");
        }
    }
    json.raw(",");
    json.key("historyLimit")
        .number(session.history_limit())
        .raw(",");
    json.key("droppedHistory")
        .number(session.dropped_history())
        .raw(",");
    json.key("historyLength")
        .number(session.history_len())
        .raw(",");
    json.key("lastStep");
    match session.last_record() {
        Some(record) => {
            json.raw(&step_json(record));
        }
        None => {
            json.raw("null");
        }
    }
    json.raw(",");
    json.key("pipeline")
        .raw(&pipeline_json(&session.cpu().pipeline))
        .raw(",");
    json.key("pendingInput");
    match session.pending_input() {
        Some(input) => {
            json.raw(&pending_input_json(input));
        }
        None => {
            json.raw("null");
        }
    }
    json.raw("}");
    json.finish()
}

/// Serialise the bounded history buffer only, so a step does not re-send it.
pub fn history_json(session: &ExecutionSession) -> String {
    let mut json = JsonWriter::with_capacity(2048);
    json.raw("{");
    json.key("historyLimit")
        .number(session.history_limit())
        .raw(",");
    json.key("droppedHistory")
        .number(session.dropped_history())
        .raw(",");
    json.key("history").raw("[");
    for (index, record) in session.history().iter().enumerate() {
        if index > 0 {
            json.raw(",");
        }
        json.raw(&step_json(record));
    }
    json.raw("]");
    json.raw("}");
    json.finish()
}

/// Serialise assembler diagnostics plus program summary information.
pub fn assembly_json(result: &AssemblyResult) -> String {
    let mut json = JsonWriter::with_capacity(2048);
    let success = result.succeeded();
    json.raw("{");
    json.key("success").boolean(success).raw(",");
    json.key("errorCount").number(result.error_count()).raw(",");
    match &result.program {
        Some(program) => {
            json.key("program").raw(&program_json(program)).raw(",");
        }
        None => {
            json.key("program").raw("null").raw(",");
        }
    }
    json.key("diagnostics").raw("[");
    for (index, diagnostic) in result.diagnostics.iter().enumerate() {
        if index > 0 {
            json.raw(",");
        }
        json.raw(&diagnostic_json(diagnostic));
    }
    json.raw("]");
    json.raw(",");
    json.key("symbols").raw("[");
    for (index, symbol) in result.symbols.iter().enumerate() {
        if index > 0 {
            json.raw(",");
        }
        json.raw("{");
        json.key("name").string(&symbol.name).raw(",");
        json.key("address").number(symbol.address).raw(",");
        json.key("kind")
            .string(match symbol.kind {
                crate::instruction::SymbolKind::Label => "label",
                crate::instruction::SymbolKind::Data => "data",
            })
            .raw(",");
        json.key("size").number(symbol.size).raw(",");
        json.key("line").number(symbol.span.line).raw(",");
        json.key("column").number(symbol.span.column);
        json.raw("}");
    }
    json.raw("]");
    json.raw("}");
    json.finish()
}

fn diagnostic_json(diagnostic: &Diagnostic) -> String {
    let mut json = JsonWriter::with_capacity(256);
    json.raw("{");
    json.key("severity")
        .string(diagnostic.severity.as_str())
        .raw(",");
    json.key("code").string(diagnostic.code).raw(",");
    json.key("message").string(&diagnostic.message).raw(",");
    json.key("line").number(diagnostic.span.line).raw(",");
    json.key("column").number(diagnostic.span.column).raw(",");
    json.key("length").number(diagnostic.span.length);
    json.raw("}");
    json.finish()
}

fn program_json(program: &AssembledProgram) -> String {
    let mut json = JsonWriter::with_capacity(4096);
    json.raw("{");
    json.key("origin").number(program.origin).raw(",");
    json.key("entry").number(program.entry).raw(",");
    json.key("instructionCount")
        .number(program.instructions.len())
        .raw(",");
    json.key("instructions").raw("[");
    for (index, instruction) in program.instructions.iter().enumerate() {
        if index > 0 {
            json.raw(",");
        }
        json.raw("{");
        json.key("address").number(instruction.address).raw(",");
        json.key("size").number(instruction.size).raw(",");
        json.key("mnemonic")
            .string(instruction.mnemonic.as_str())
            .raw(",");
        json.key("text").string(&instruction.text).raw(",");
        json.key("line").number(instruction.span.line).raw(",");
        json.key("column").number(instruction.span.column).raw(",");
        json.key("length").number(instruction.span.length);
        json.raw("}");
    }
    json.raw("]");
    json.raw(",");
    json.key("data").raw("[");
    for (index, data) in program.data.iter().enumerate() {
        if index > 0 {
            json.raw(",");
        }
        json.raw("{");
        json.key("address").number(data.address).raw(",");
        json.key("size").number(data.size).raw(",");
        json.key("line").number(data.span.line);
        json.raw("}");
    }
    json.raw("]");
    json.raw(",");
    json.key("codeSize").number(code_size(program));
    json.raw("}");
    json.finish()
}

/// Total number of bytes occupied by instructions, for the UI's byte counter.
fn code_size(program: &AssembledProgram) -> u32 {
    program.instructions.iter().map(|item| item.size).sum()
}

/// Mnemonics the interpreter can execute today, for the UI's guidance panel.
pub fn supported_mnemonics() -> Vec<&'static str> {
    const SUPPORTED: &[Mnemonic] = &[
        Mnemonic::Shl,
        Mnemonic::Shr,
        Mnemonic::Sar,
        Mnemonic::Rol,
        Mnemonic::Ror,
        Mnemonic::Rcl,
        Mnemonic::Rcr,
        Mnemonic::Mul,
        Mnemonic::Imul,
        Mnemonic::Div,
        Mnemonic::Idiv,
        Mnemonic::Push,
        Mnemonic::Pop,
        Mnemonic::Call,
        Mnemonic::Ret,
        Mnemonic::Iret,
        Mnemonic::Pushf,
        Mnemonic::Popf,
        Mnemonic::Cli,
        Mnemonic::Sti,
        Mnemonic::Cld,
        Mnemonic::Std,
        Mnemonic::Int,
        Mnemonic::Jns,
        Mnemonic::Jcxz,
        Mnemonic::Loop,
        Mnemonic::Loope,
        Mnemonic::Loopne,
        Mnemonic::Mov,
        Mnemonic::Add,
        Mnemonic::Adc,
        Mnemonic::Sub,
        Mnemonic::Sbb,
        Mnemonic::Cmp,
        Mnemonic::And,
        Mnemonic::Or,
        Mnemonic::Xor,
        Mnemonic::Inc,
        Mnemonic::Dec,
        Mnemonic::Neg,
        Mnemonic::Not,
        Mnemonic::Nop,
        Mnemonic::Hlt,
        Mnemonic::Jmp,
        Mnemonic::Je,
        Mnemonic::Jne,
        Mnemonic::Ja,
        Mnemonic::Jbe,
        Mnemonic::Jc,
        Mnemonic::Jnc,
        Mnemonic::Jg,
        Mnemonic::Jge,
        Mnemonic::Jl,
        Mnemonic::Jle,
        Mnemonic::Jp,
        Mnemonic::Jnp,
        Mnemonic::Jo,
        Mnemonic::Jno,
        Mnemonic::Js,
    ];
    SUPPORTED.iter().map(|mnemonic| mnemonic.as_str()).collect()
}

/// Read a bounded window of memory as `[address, byte]` pairs.
pub fn memory_window_json(memory: &crate::memory::Memory, address: u32, length: u32) -> String {
    let start = address & ADDRESS_MASK;
    let limit = length.min(4096);
    let mut json = JsonWriter::with_capacity(64 + limit as usize * 16);
    json.raw("{");
    json.key("address").number(start).raw(",");
    json.key("length").number(limit).raw(",");
    json.key("memorySize").number(MEMORY_SIZE).raw(",");
    json.key("bytes").raw("[");
    for offset in 0..limit {
        if offset > 0 {
            json.raw(",");
        }
        json.raw(
            &memory
                .read_physical_byte((start + offset) & ADDRESS_MASK)
                .to_string(),
        );
    }
    json.raw("]");
    json.raw("}");
    json.finish()
}

/// The 8086 register order used by the UI.
pub const REGISTER_ORDER: [&str; 12] = [
    "ax", "bx", "cx", "dx", "si", "di", "bp", "sp", "cs", "ds", "es", "ss",
];

/// Address of the first instruction, or the origin when there is none.
pub fn entry_of(program: &AssembledProgram) -> u16 {
    program.entry
}

/// Origin constant re-exported so the UI can label address zero.
pub const MEMORY_ORIGIN: u16 = ORIGIN;

/// Encode results use hexadecimal strings to keep the JSON payload compact.
pub fn encoding_json(result: &crate::encoder::EncodedProgram) -> String {
    fn hex(bytes: &[u8]) -> String {
        use std::fmt::Write;
        let mut text = String::with_capacity(bytes.len() * 2);
        for byte in bytes {
            write!(text, "{byte:02X}").unwrap();
        }
        text
    }
    let mut json = JsonWriter::new();
    json.raw("{").key("success").boolean(true).raw(",");
    json.key("origin").number(result.origin).raw(",");
    json.key("entry").number(result.entry).raw(",");
    json.key("codeSize").number(result.code_size).raw(",");
    json.key("dataSize").number(result.data_size).raw(",");
    json.key("hex").string(&hex(&result.bytes)).raw(",");
    json.key("instructions").raw("[");
    for (index, instruction) in result.instructions.iter().enumerate() {
        if index != 0 {
            json.raw(",");
        }
        json.raw("{")
            .key("address")
            .number(instruction.address)
            .raw(",");
        json.key("mnemonic")
            .string(instruction.mnemonic.as_str())
            .raw(",");
        json.key("line").number(instruction.span.line).raw(",");
        json.key("column").number(instruction.span.column).raw(",");
        json.key("length").number(instruction.span.length).raw(",");
        json.key("hex").string(&hex(&instruction.bytes)).raw(",");
        json.key("opcode").number(instruction.bytes[0]).raw(",");
        json.key("modrmOffset");
        if let Some(offset) = instruction.modrm_offset {
            json.number(offset);
        } else {
            json.raw("null");
        }
        json.raw(",").key("fields").raw("[");
        for (index, field) in instruction.fields.iter().enumerate() {
            if index != 0 {
                json.raw(",");
            }
            json.raw("{").key("kind").string(field.kind).raw(",");
            json.key("offset").number(field.offset).raw(",");
            json.key("width").number(field.width).raw(",");
            json.key("value").number(field.value).raw("}");
        }
        json.raw("]}");
    }
    json.raw("],").key("sourceValues").raw("[");
    for (index, value) in result.source_values.iter().enumerate() {
        if index != 0 {
            json.raw(",");
        }
        json.raw("{").key("line").number(value.span.line).raw(",");
        json.key("column").number(value.span.column).raw(",");
        json.key("length").number(value.span.length).raw(",");
        json.key("value").number(value.value).raw(",");
        json.key("width").number(value.size.bits()).raw(",");
        json.key("address").boolean(value.address).raw("}");
    }
    json.raw("]}");
    json.finish()
}
