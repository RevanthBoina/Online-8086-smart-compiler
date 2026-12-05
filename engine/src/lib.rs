//! Browser-capable 8086 engine.
//!
//! The crate implements the lexer, parser, symbol table and two-pass
//! assembler, plus a stepwise interpreter for the assembled instruction IR.
//! It emits flat 8086 machine code and is independent of the browser UI.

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
pub use execution::{
    ExecutionSession, ExecutionStatus, FlagChange, RegisterChange, StepRecord,
    DEFAULT_HISTORY_LIMIT, HARD_STEP_LIMIT,
};
pub use faults::{FaultLocation, RuntimeFault};
pub use flags::Flags;
pub use memory::Memory;
pub use registers::Registers;

/// Version of the WebAssembly boundary.
///
/// Version 2 replaced the ABI-v1 connectivity probe with the full
/// assemble/execute/step interface in [`crate::wasm`].
pub const ABI_VERSION: u32 = 4;

/// A dependency-free WASM export used by the frontend to verify the engine loaded.
#[no_mangle]
pub extern "C" fn engine_abi_version() -> u32 {
    ABI_VERSION
}

pub mod wasm;

#[cfg(test)]
mod tests {
    #[test]
    fn temporary_diagnostic() {
        for target in ["lib", "abi", "execution", "phase5", "machine_execution"] {
            let mut args = vec!["test"];
            if target == "lib" {
                args.push("--lib");
            } else {
                args.extend(["--test", target]);
            }
            args.extend(["--", "--nocapture", "--skip", "tests::temporary_diagnostic"]);
            let result = std::process::Command::new("cargo")
                .args(args)
                .env("CARGO_TERM_COLOR", "never")
                .output()
                .unwrap();
            let output = format!(
                "{}\n{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
            let lines: Vec<_> = output
                .lines()
                .filter(|line| {
                    line.contains("FAILED")
                        || line.contains("panicked")
                        || line.contains("assertion")
                        || line.contains("left:")
                        || line.contains("right:")
                        || line.contains("error[")
                        || line.contains("error:")
                })
                .collect();
            println!(
                "::error title={target}::{}",
                lines
                    .join("%0A")
                    .replace('%', "%25")
                    .replace("%250A", "%0A")
            );
        }
        panic!("temporary diagnostic");
    }

    #[test]
    fn exports_expected_abi_version() {
        assert_eq!(super::engine_abi_version(), 4);
    }
}
