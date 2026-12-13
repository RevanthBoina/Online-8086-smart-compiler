//! Loading the program image into memory.
//!
//! The CPU writes code *and* data into the 1 MiB space when a session starts,
//! so the Memory panel, the prefetch queue and the decoder all read the same
//! bytes. These tests pin that contract at the `Memory` level.

mod support;

use assembly_engine::memory::Memory;
use assembly_engine::execution::ExecutionSession;
use assembly_engine::{assemble, encode};
use support::{program, CANONICAL_BYTES, CANONICAL_SOURCE};

/// The bytes of the canonical program, with its declared data after the code.
const SAMPLE: &str = "MOV AX, 1234h\nHLT\nvalue: DB 0ABh, 0CDh\nwordval: DW 1234h";
/// MOV AX,1234h / HLT / value: ABh, CDh / wordval: DW 1234h
const SAMPLE_BYTES: [u8; 8] = [0xb8, 0x34, 0x12, 0xf4, 0xab, 0xcd, 0x34, 0x12];

#[test]
fn encoded_image_loads_code_and_data_at_segment_origin() {
    let result = assemble(SAMPLE);
    assert!(result.succeeded(), "{:?}", result.diagnostics);
    let mut image = encode(&result.program.unwrap()).unwrap();
    image.origin = 0x10;
    let mut memory = Memory::new();
    memory.load_encoded_image(&image).unwrap();
    for (offset, expected) in image.bytes.iter().enumerate() {
        assert_eq!(memory.read_byte(0, 0x10 + offset as u16), *expected);
    }
    assert_eq!(memory.read_byte(0, 0), 0);
    assert!(memory.take_changes().is_empty());
}

#[test]
fn overlong_image_is_rejected_before_any_write() {
    let result = assemble("HLT");
    let mut image = encode(&result.program.unwrap()).unwrap();
    image.origin = 0xffff;
    image.bytes.push(0x90);
    let mut memory = Memory::new();
    assert!(memory.load_encoded_image(&image).is_err());
    assert_eq!(memory.read_byte(0, 0xffff), 0);
}

#[test]
fn a_session_starts_with_the_whole_image_in_memory() {
    let session = ExecutionSession::new(program(SAMPLE));
    let memory = session.memory();
    for (offset, expected) in SAMPLE_BYTES.iter().enumerate() {
        assert_eq!(memory.read_byte(0, offset as u16), *expected, "byte {offset}");
    }
    // Nothing outside the image is touched.
    assert_eq!(memory.read_byte(0, SAMPLE_BYTES.len() as u16), 0);
}

#[test]
fn the_canonical_program_is_in_memory_exactly_as_it_executes() {
    let session = ExecutionSession::new(program(CANONICAL_SOURCE));
    for (offset, expected) in CANONICAL_BYTES.iter().enumerate() {
        assert_eq!(session.memory().read_byte(0, offset as u16), *expected);
    }
}

#[test]
fn code_bytes_are_patched_without_touching_live_data() {
    // Edits re-attach source to a running checkpoint: code may change, but the
    // data the program produced must survive.
    let first = assemble("MOV AX, 1\nMOV WORD PTR [20h], AX\nADD AX, 1\nHLT");
    let mut session = ExecutionsForTest::start(first);

    let edited = assemble("MOV AX, 1\nMOV WORD PTR [20h], AX\nADD AX, 2\nHLT");
    session
        .apply_program(edited.program.unwrap(), edited.symbols)
        .unwrap();

    assert_eq!(session.memory().read_word(0, 0x20), 1);
    // MOV AX,1 (3) + MOV [20h],AX (4) makes `ADD AX, 2` start at 7; its bytes
    // are 05 02 00, so the patched immediate is 2 where 1 used to be.
    assert_eq!(session.memory().read_byte(0, 8), 0x02);
}

/// A tiny shim so the test above reads like the real workflow.
struct ExecutionsForTest;

impl ExecutionsForTest {
    fn start(result: assembly_engine::AssemblyResult) -> ExecutionSession {
        let mut session = ExecutionSession::with_symbols(result.program.unwrap(), result.symbols);
        session.run(2);
        session
    }
}
