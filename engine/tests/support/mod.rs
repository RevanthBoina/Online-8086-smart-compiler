//! Fixtures shared by the engine's integration tests.
//!
//! Before this module existed, `program`, `session`, `halted` and the canonical
//! program were copy-pasted into three test files (and the golden byte string
//! into six places). They live here now, so a change to the canonical program is
//! a one-line change and every suite keeps agreeing.

#![allow(dead_code)]

use assembly_engine::assemble;
use assembly_engine::execution::{ExecutionSession, ExecutionStatus};
use assembly_engine::instruction::AssembledProgram;
use assembly_engine::wasm_helpers::{
    engine_alloc, engine_assemble, engine_dealloc, engine_reset_allocator, read_result,
};

/// The program the browser, the harness and the Playwright suite all run.
///
/// AX = 000Fh, BX = 000Ah, CX = 000Fh; it halts after five instructions.
pub const CANONICAL_SOURCE: &str = "MOV AX, 5\nMOV BX, 10\nADD AX, BX\nMOV CX, AX\nHLT\n";

/// The canonical program's final AX, BX and CX values.
pub const CANONICAL_AX: u16 = 0x000f;
pub const CANONICAL_BX: u16 = 0x000a;
pub const CANONICAL_CX: u16 = 0x000f;

/// The flat machine-code image of [`CANONICAL_SOURCE`].
pub const CANONICAL_BYTES: [u8; 11] = [
    0xb8, 0x05, 0x00, // MOV AX, 5
    0xbb, 0x0a, 0x00, // MOV BX, 10
    0x01, 0xd8, // ADD AX, BX
    0x89, 0xc1, // MOV CX, AX
    0xf4, // HLT
];

/// Assemble source that must succeed.
pub fn program(source: &str) -> AssembledProgram {
    let result = assemble(source);
    assert!(
        result.succeeded(),
        "expected successful assembly, diagnostics: {:#?}",
        result.diagnostics
    );
    result.program.expect("program")
}

/// Start an execution session for source.
pub fn session(source: &str) -> ExecutionSession {
    ExecutionSession::new(program(source))
}

/// Run to completion and assert the program halted (not faulted).
pub fn halted(source: &str) -> ExecutionSession {
    let mut session = session(source);
    assert_eq!(
        session.run(1_000),
        ExecutionStatus::Halted,
        "session ended as {:?} with {:?}",
        session.status(),
        session.fault()
    );
    session
}

/// Assemble source through the exported ABI and return the JSON report.
pub fn assemble_json(source: &str) -> String {
    engine_reset_allocator();
    let bytes = source.as_bytes();
    let pointer = engine_alloc(bytes.len());
    assert!(!pointer.is_null(), "engine_alloc returned null");
    // Safety: freshly allocated, registered block of `bytes.len()` bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer, bytes.len());
        let result = read_result(engine_assemble(pointer, bytes.len()));
        engine_dealloc(pointer, bytes.len());
        result
    }
}
