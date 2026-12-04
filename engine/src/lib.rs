//! Browser-capable 8086 engine.
//!
//! The crate implements the lexer, parser, symbol table and two-pass
//! assembler, plus a stepwise interpreter for the assembled instruction IR.
//! It does not emit machine-code bytes and is independent of the browser UI.

pub mod assembler;
pub mod cpu;
pub mod diagnostics;
pub mod execute;
pub mod execution;
pub mod flags;
pub mod instruction;
pub mod lexer;
pub mod memory;
pub mod parser;
pub mod registers;
pub mod symbols;

pub use assembler::{assemble, AssemblyResult, ORIGIN};
pub use cpu::{Cpu, CpuStatus};
pub use execution::{ExecutionSession, ExecutionStatus, RuntimeFault, StepRecord, HARD_STEP_LIMIT};
pub use flags::Flags;
pub use memory::Memory;
pub use registers::Registers;

/// Version of the small, stable WebAssembly boundary.
pub const ABI_VERSION: u32 = 1;

/// A dependency-free WASM export used by the frontend to verify the engine loaded.
#[no_mangle]
pub extern "C" fn engine_abi_version() -> u32 {
    ABI_VERSION
}

#[cfg(test)]
mod tests {
    #[test]
    fn exports_expected_abi_version() {
        assert_eq!(super::engine_abi_version(), 1);
    }
}
