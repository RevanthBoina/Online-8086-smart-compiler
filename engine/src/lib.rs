//! Foundation for the browser-based 8086 engine. Execution is not implemented yet.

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
