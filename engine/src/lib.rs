//! Browser-capable 8086 engine.
//!
//! This phase implements the lexer, parser, symbol table and two-pass
//! assembler. CPU execution is not implemented yet.

pub mod assembler;
pub mod diagnostics;
pub mod instruction;
pub mod lexer;
pub mod parser;
pub mod symbols;

pub use assembler::{assemble, AssemblyResult, ORIGIN};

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
