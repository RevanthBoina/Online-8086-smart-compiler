//! Browser-capable 8086 engine.
//!
//! The crate implements the lexer, parser, symbol table, two-pass assembler and
//! flat 8086 encoder, plus a stepwise interpreter that fetches and decodes the
//! machine code it assembled. It is independent of the browser UI.

pub mod assembler;
pub mod cpu;
pub mod decoder;
pub mod diagnostics;
pub mod encoder;
pub mod execute;
pub mod execution;
pub mod faults;
pub mod flags;
pub mod instruction;
pub mod lexer;
pub mod memory;
pub mod parser;
pub mod prefetch;
pub mod registers;
pub mod serialize;
pub mod symbols;

pub use assembler::{assemble, AssemblyResult, ORIGIN};
pub use cpu::{Cpu, CpuStatus};
pub use encoder::{encode, EncodedProgram, EncodingError};
pub use execution::{
    ExecutionSession, ExecutionStatus, FlagChange, RegisterChange, StepRecord,
    DEFAULT_HISTORY_LIMIT, HARD_STEP_LIMIT,
};
pub use faults::{FaultLocation, RuntimeFault};
pub use flags::Flags;
pub use instruction::{AssembledProgram, SymbolInfo};
pub use memory::Memory;
pub use registers::Registers;

/// Version of the WebAssembly boundary.
///
/// v1 was a connectivity probe. v2 added the full assemble/execute/step
/// interface, v3 added checkpoints (`engine_apply_source`) and kept a session
/// when assembly failed, and v4 added machine-code reporting (`engine_encode`,
/// step bytes) plus typed prefetch/decode faults. See [`crate::wasm`].
pub const ABI_VERSION: u32 = 4;

/// A dependency-free WASM export used by the frontend to verify the engine loaded.
#[no_mangle]
pub extern "C" fn engine_abi_version() -> u32 {
    ABI_VERSION
}

pub mod wasm;
/// Safe wrappers over the exported boundary, shared by the integration suites
/// so the length-prefixed result protocol is implemented once.
///
/// The module itself lives in [`wasm`] next to the exports it wraps; this
/// re-export keeps its public path short (`assembly_engine::wasm_helpers`).
pub use wasm::wasm_helpers;

#[cfg(test)]
mod tests {
    #[test]
    fn exports_expected_abi_version() {
        assert_eq!(super::engine_abi_version(), 4);
    }
}
