//! The WebAssembly boundary between the Rust engine and the browser UI.
//!
//! ## Contract (ABI v4)
//!
//! The host owns every allocation. Calls that return JSON follow the same
//! pattern:
//!
//! 1. `engine_alloc(len) -> ptr` reserves `len` writable bytes.
//! 2. The host copies UTF-8 source into `memory[ptr..ptr+len]`.
//! 3. A command function returns a `JSON_BUFFER` pointer.
//! 4. The host reads a little-endian `u32` length at that pointer, then
//!    `length` UTF-8 bytes at `pointer + 4`.
//! 5. The host calls `engine_dealloc(pointer, length + 4)`.
//!
//! Every command replaces the previous JSON buffer, so at most one result is
//! alive at a time and no result can leak. `engine_reset_allocator()` frees
//! everything the engine allocated, which is what the browser calls when it
//! reloads the module.
//!
//! All payloads are JSON. Field names are fixed by [`crate::serialize`] and the
//! TypeScript types in `web/src/engine.ts`.

use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::assembler::assemble;
use crate::diagnostics::{codes, Diagnostic};
use crate::execution::{ExecutionSession, HARD_STEP_LIMIT};
use crate::serialize;

thread_local! {
    /// One live buffer per address, so the host can free exactly what it got.
    static BUFFERS: RefCell<BTreeMap<usize, (usize, usize)>> = const { RefCell::new(BTreeMap::new()) };
    /// Address of the most recent JSON result (header + payload).
    static RESULT: RefCell<usize> = const { RefCell::new(0) };
    /// The active execution session, if any.
    static SESSION: RefCell<Option<ExecutionSession>> = const { RefCell::new(None) };
    /// Last error raised by a malformed call, surfaced as a JSON fault.
    static LAST_ERROR: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Maximum accepted source size, in bytes.
pub const MAX_SOURCE_BYTES: usize = 1 << 20;

/// Serialised size of the JSON header that precedes each payload.
pub const JSON_HEADER_BYTES: usize = 4;

fn allocate(length: usize) -> *mut u8 {
    if length == 0 {
        return std::ptr::null_mut();
    }
    let mut layout_bytes = vec![0u8; length];
    let pointer = layout_bytes.as_mut_ptr();
    let capacity = layout_bytes.capacity();
    std::mem::forget(layout_bytes);
    BUFFERS.with(|buffers| {
        buffers
            .borrow_mut()
            .insert(pointer as usize, (length, capacity))
    });
    pointer
}

fn release(pointer: *mut u8, length: usize) {
    if pointer.is_null() || length == 0 {
        return;
    }
    let owned = BUFFERS.with(|buffers| {
        let mut buffers = buffers.borrow_mut();
        match buffers.get(&(pointer as usize)) {
            Some(&(actual, _)) if actual == length => buffers.remove(&(pointer as usize)),
            _ => None,
        }
    });
    if let Some((actual, capacity)) = owned {
        // Only registered metadata is used to reconstruct the allocation.
        unsafe {
            drop(Vec::from_raw_parts(pointer, actual, capacity));
        }
    }
}

/// Replace the previous JSON result with `payload` and return its pointer.
fn store_result(payload: String) -> *mut u8 {
    let previous = RESULT.with(|result| result.replace(0));
    if previous != 0 {
        release_export(previous);
    }

    let payload_length = payload.len();
    let total = payload_length + JSON_HEADER_BYTES;
    let pointer = allocate(total);
    if pointer.is_null() {
        LAST_ERROR.with(|error| {
            *error.borrow_mut() = Some("out of memory".to_string());
        });
        return std::ptr::null_mut();
    }
    // Safety: `allocate` reserved `total` writable bytes at `pointer`.
    unsafe {
        std::ptr::copy_nonoverlapping(
            (payload_length as u32).to_le_bytes().as_ptr(),
            pointer,
            JSON_HEADER_BYTES,
        );
        std::ptr::copy_nonoverlapping(
            payload.as_ptr(),
            pointer.add(JSON_HEADER_BYTES),
            payload_length,
        );
    }
    RESULT.with(|result| result.replace(pointer as usize));
    pointer
}

/// Free a result returned by [`store_result`] (`length + header` bytes).
fn release_export(pointer: usize) {
    let length = BUFFERS.with(|buffers| buffers.borrow().get(&pointer).copied());
    if let Some((length, _)) = length {
        release(pointer as *mut u8, length);
    }
}

fn with_session<T>(action: impl FnOnce(&mut ExecutionSession) -> T) -> Option<T> {
    SESSION.with(|session| session.borrow_mut().as_mut().map(action))
}

fn no_session_json() -> String {
    let mut json = serialize::JsonWriter::new();
    json.raw("{");
    json.key("kind").string("no-session").raw(",");
    json.key("message")
        .string("No execution session is active. Assemble the source first.");
    json.raw("}");
    json.finish()
}

fn error_result(message: &str) -> *mut u8 {
    LAST_ERROR.with(|error| {
        *error.borrow_mut() = Some(message.to_string());
    });
    let mut json = serialize::JsonWriter::new();
    json.raw("{");
    json.key("kind").string("invalid-call").raw(",");
    json.key("message").string(message);
    json.raw("}");
    store_result(json.finish())
}

// ---------------------------------------------------------------------------
// Memory management exports
// ---------------------------------------------------------------------------

/// Reserve `length` writable bytes for the host. Returns null on failure.
#[no_mangle]
pub extern "C" fn engine_alloc(length: usize) -> *mut u8 {
    if length > MAX_SOURCE_BYTES * 8 {
        return std::ptr::null_mut();
    }
    allocate(length)
}

/// Release a block obtained from [`engine_alloc`] or a command result.
#[no_mangle]
pub extern "C" fn engine_dealloc(pointer: *mut u8, length: usize) {
    let previous = RESULT.with(|result| result.borrow().to_owned());
    if pointer as usize == previous
        && BUFFERS.with(|buffers| {
            buffers
                .borrow()
                .get(&(pointer as usize))
                .is_some_and(|&(actual, _)| actual == length)
        })
    {
        RESULT.with(|result| result.replace(0));
    }
    release(pointer, length);
}

/// Free every outstanding allocation. Called when the module is reloaded.
#[no_mangle]
pub extern "C" fn engine_reset_allocator() {
    let pointers: Vec<(usize, usize)> = BUFFERS.with(|buffers| {
        buffers
            .borrow()
            .iter()
            .map(|(pointer, (length, _))| (*pointer, *length))
            .collect()
    });
    for (pointer, length) in pointers {
        release(pointer as *mut u8, length);
    }
    BUFFERS.with(|buffers| buffers.borrow_mut().clear());
    RESULT.with(|result| result.replace(0));
    SESSION.with(|session| session.borrow_mut().take());
}

/// Number of live allocations. Exposed for leak tests.
#[no_mangle]
pub extern "C" fn engine_live_allocations() -> u32 {
    BUFFERS.with(|buffers| buffers.borrow().len() as u32)
}

/// Size of the engine's address space, for UI range checks.
#[no_mangle]
pub extern "C" fn engine_memory_size() -> u32 {
    crate::memory::MEMORY_SIZE as u32
}

/// The engine's hard execution ceiling.
#[no_mangle]
pub extern "C" fn engine_hard_step_limit() -> u32 {
    HARD_STEP_LIMIT
}

// ---------------------------------------------------------------------------
// JSON commands
// ---------------------------------------------------------------------------

/// Read raw bytes from a host allocation.
///
/// # Safety
/// `pointer` must come from [`engine_alloc`] with the same `length`, except
/// when `pointer` is null and `length` is zero (empty input).
unsafe fn read_bytes(pointer: *const u8, length: usize) -> Option<Vec<u8>> {
    if length == 0 {
        return pointer.is_null().then(Vec::new);
    }
    if pointer.is_null() || length > MAX_SOURCE_BYTES {
        return None;
    }
    if !BUFFERS.with(|buffers| {
        buffers
            .borrow()
            .get(&(pointer as usize))
            .is_some_and(|&(actual, _)| actual == length)
    }) {
        return None;
    }
    // Safety: the registry confirms this exact live allocation.
    Some(std::slice::from_raw_parts(pointer, length).to_vec())
}

/// Read UTF-8 source from a host allocation.
///
/// # Safety
/// `pointer` must come from [`engine_alloc`] with the same `length`.
unsafe fn read_source(pointer: *const u8, length: usize) -> Option<String> {
    if pointer.is_null() || length == 0 {
        return None;
    }
    let bytes = read_bytes(pointer, length)?;
    String::from_utf8(bytes).ok()
}

/// Assemble `length` bytes of UTF-8 source and start a fresh session.
///
/// # Safety
/// `pointer`/`length` must describe a live [`engine_alloc`] block.
#[no_mangle]
pub unsafe extern "C" fn engine_assemble(pointer: *const u8, length: usize) -> *mut u8 {
    let Some(source) = read_source(pointer, length) else {
        return error_result("source must be valid UTF-8 read from engine_alloc memory");
    };
    let mut result = assemble(&source);
    if let Some(program) = result.program.clone() {
        match ExecutionSession::try_with_symbols(program, result.symbols.clone()) {
            Ok(session) => {
                SESSION.with(|slot| *slot.borrow_mut() = Some(session));
            }
            Err(error) => {
                result.diagnostics.push(Diagnostic::error(
                    codes::ENCODING_ERROR,
                    error.message,
                    error.span,
                ));
                result.program = None;
            }
        }
    }
    let payload = serialize::assembly_json(&result);

    store_result(payload)
}

/// Assemble and atomically attach compatible source to an existing checkpoint.
///
/// # Safety
/// The pointer must describe a registered source allocation.
#[no_mangle]
pub unsafe extern "C" fn engine_apply_source(pointer: *const u8, length: usize) -> *mut u8 {
    let Some(source) = read_source(pointer, length) else {
        return error_result("source must be valid UTF-8 read from engine_alloc memory");
    };
    let result = assemble(&source);
    let compatibility = match result.program.clone() {
        Some(program) => {
            match with_session(|session| session.apply_program(program, result.symbols.clone())) {
                Some(outcome) => outcome.err(),
                None => Some("No execution session is active".to_string()),
            }
        }
        None => None,
    };
    let applied = result.program.is_some() && compatibility.is_none();
    let mut json = serialize::JsonWriter::new();
    json.raw("{").key("applied").boolean(applied).raw(",");
    json.key("report")
        .raw(&serialize::assembly_json(&result))
        .raw(",");
    json.key("compatibilityError");
    match compatibility {
        Some(message) => {
            json.string(&message);
        }
        None => {
            json.raw("null");
        }
    }
    json.raw("}");
    store_result(json.finish())
}

/// Restore the state before the latest retained successful instruction.
#[no_mangle]
pub extern "C" fn engine_step_back() -> *mut u8 {
    match with_session(|session| {
        session.step_back();
        serialize::session_json(session)
    }) {
        Some(payload) => store_result(payload),
        None => store_result(no_session_json()),
    }
}

/// Full session snapshot as JSON (status, IP, registers, flags, fault).
#[no_mangle]
pub extern "C" fn engine_session_state() -> *mut u8 {
    match with_session(|session| serialize::session_json(session)) {
        Some(payload) => store_result(payload),
        None => store_result(no_session_json()),
    }
}

/// Execute one instruction and return the updated session state.
#[no_mangle]
pub extern "C" fn engine_step() -> *mut u8 {
    let outcome = with_session(|session| {
        let _ = session.step_outcome();
        serialize::session_json(session)
    });
    match outcome {
        Some(payload) => store_result(payload),
        None => store_result(no_session_json()),
    }
}

/// Submit keyboard input bytes for a pending DOS INT 21h input request.
///
/// # Safety
/// `pointer`/`length` must describe a live [`engine_alloc`] block, or be
/// `(null, 0)` for empty input (e.g. an empty buffered line).
#[no_mangle]
pub unsafe extern "C" fn engine_submit_input(pointer: *const u8, length: usize) -> *mut u8 {
    let Some(bytes) = read_bytes(pointer, length) else {
        return error_result("input must be read from engine_alloc memory");
    };
    let outcome = with_session(|session| match session.submit_input(&bytes) {
        Ok(_) => serialize::session_json(session),
        Err(error) => {
            let mut json = serialize::JsonWriter::new();
            json.raw("{");
            json.key("kind").string(error.kind()).raw(",");
            json.key("message").string(&error.message());
            json.raw("}");
            json.finish()
        }
    });
    match outcome {
        Some(payload) => store_result(payload),
        None => store_result(no_session_json()),
    }
}

/// Execute at most `steps` instructions. Leaves the session resumable.
#[no_mangle]
pub extern "C" fn engine_run(steps: u32) -> *mut u8 {
    let outcome = with_session(|session| {
        session.run(steps);
        serialize::session_json(session)
    });
    match outcome {
        Some(payload) => store_result(payload),
        None => store_result(no_session_json()),
    }
}

/// Run until HLT, a fault or the hard limit.
#[no_mangle]
pub extern "C" fn engine_continue() -> *mut u8 {
    let outcome = with_session(|session| {
        session.continue_running();
        serialize::session_json(session)
    });
    match outcome {
        Some(payload) => store_result(payload),
        None => store_result(no_session_json()),
    }
}

/// Restart the current program from its entry point with clean state.
///
/// Returns the fresh session state, or the "no session" marker when nothing
/// has been assembled yet.
#[no_mangle]
pub extern "C" fn engine_reset() -> *mut u8 {
    let outcome = with_session(|session| {
        session.reset();
        serialize::session_json(session)
    });
    match outcome {
        Some(payload) => store_result(payload),
        None => store_result(no_session_json()),
    }
}

/// Drop the active session entirely.
#[no_mangle]
pub extern "C" fn engine_clear_session() -> *mut u8 {
    SESSION.with(|slot| {
        *slot.borrow_mut() = None;
    });
    store_result(no_session_json())
}

/// Change how many step records the session retains.
///
/// The limit is clamped to `1..=4096` so the browser cannot ask for an
/// unbounded buffer.
#[no_mangle]
pub extern "C" fn engine_set_history_limit(limit: u32) -> *mut u8 {
    let clamped = limit.clamp(1, 4096) as usize;
    let outcome = with_session(|session| {
        session.set_history_limit(clamped);
        serialize::session_json(session)
    });
    match outcome {
        Some(payload) => store_result(payload),
        None => store_result(no_session_json()),
    }
}

/// Bounded history window (`historyLimit`, `droppedHistory`, `history`).
#[no_mangle]
pub extern "C" fn engine_history() -> *mut u8 {
    match with_session(|session| serialize::history_json(session)) {
        Some(payload) => store_result(payload),
        None => store_result(no_session_json()),
    }
}

/// Read `length` memory bytes starting at `address`.
///
/// `length` is clamped to 4096 so the UI can never ask for the whole megabyte.
#[no_mangle]
pub extern "C" fn engine_read_memory(address: u32, length: u32) -> *mut u8 {
    match with_session(|session| serialize::memory_window_json(session.memory(), address, length)) {
        Some(payload) => store_result(payload),
        None => store_result(no_session_json()),
    }
}

/// The last malformed-call error, or `null`.
#[no_mangle]
pub extern "C" fn engine_last_error() -> *mut u8 {
    let message = LAST_ERROR.with(|error| error.borrow().clone());
    let payload = match message {
        Some(message) => {
            let mut json = serialize::JsonWriter::new();
            json.raw("{");
            json.key("message").string(&message);
            json.raw("}");
            json.finish()
        }
        None => "null".to_string(),
    };
    store_result(payload)
}

/// Mnemonics the interpreter currently executes, as a JSON string array.
#[no_mangle]
pub extern "C" fn engine_supported_mnemonics() -> *mut u8 {
    let mut json = serialize::JsonWriter::new();
    json.raw("[");
    for (index, mnemonic) in serialize::supported_mnemonics().iter().enumerate() {
        if index > 0 {
            json.raw(",");
        }
        json.string(mnemonic);
    }
    json.raw("]");
    store_result(json.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_result(pointer: *mut u8) -> String {
        assert!(!pointer.is_null(), "null result pointer");
        // Safety: `store_result` wrote a header followed by UTF-8 payload.
        unsafe {
            let mut header = [0u8; JSON_HEADER_BYTES];
            std::ptr::copy_nonoverlapping(pointer, header.as_mut_ptr(), JSON_HEADER_BYTES);
            let length = u32::from_le_bytes(header) as usize;
            let bytes = std::slice::from_raw_parts(pointer.add(JSON_HEADER_BYTES), length);
            String::from_utf8(bytes.to_vec()).expect("utf-8 payload")
        }
    }

    fn assemble_source(source: &str) -> String {
        let bytes = source.as_bytes();
        let pointer = engine_alloc(bytes.len());
        // Safety: freshly allocated writable block.
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer, bytes.len());
            read_result(engine_assemble(pointer, bytes.len()))
        }
    }

    #[test]
    fn alloc_and_dealloc_round_trip() {
        engine_reset_allocator();
        let pointer = engine_alloc(16);
        assert!(!pointer.is_null());
        assert_eq!(engine_live_allocations(), 1);
        engine_dealloc(pointer, 16);
        assert_eq!(engine_live_allocations(), 0);
    }

    #[test]
    fn assemble_returns_structured_json() {
        let json = assemble_source("MOV AX, 5\nHLT");
        assert!(json.contains("\"success\":true"), "{json}");
        assert!(json.contains("\"instructionCount\":2"), "{json}");
    }

    #[test]
    fn invalid_source_returns_diagnostics() {
        let json = assemble_source("MOV AX, [");
        assert!(json.contains("\"success\":false"), "{json}");
        assert!(json.contains("\"code\":\"E2"), "{json}");
    }

    #[test]
    fn session_state_and_step_report_real_values() {
        assemble_source("MOV AX, 5\nADD AX, 10\nHLT");
        let state = read_result(engine_session_state());
        assert!(state.contains("\"status\":\"ready\""), "{state}");
        let stepped = read_result(engine_step());
        assert!(stepped.contains("\"ax\":5"), "{stepped}");
        assert!(stepped.contains("\"ip\":3"), "{stepped}");
    }

    #[test]
    fn run_reports_paused_status_when_budget_runs_out() {
        assemble_source("again: JMP again");
        let state = read_result(engine_run(3));
        assert!(state.contains("\"status\":\"paused\""), "{state}");
        assert!(state.contains("\"stepCount\":3"), "{state}");
        assert!(state.contains("\"resumable\":true"), "{state}");
    }

    #[test]
    fn reset_clears_registers() {
        assemble_source("MOV AX, 5\nHLT");
        read_result(engine_step());
        let state = read_result(engine_reset());
        assert!(state.contains("\"ax\":0"), "{state}");
        assert!(state.contains("\"status\":\"ready\""), "{state}");
    }

    #[test]
    fn memory_reads_are_bounded() {
        assemble_source("value: DB 1, 2, 3\nHLT");
        let window = read_result(engine_read_memory(0, 8));
        assert!(window.contains("\"bytes\":[1,2,3,244,0,0,0,0]"), "{window}");
        let clamped = read_result(engine_read_memory(0, 999_999));
        assert!(clamped.contains("\"length\":4096"), "{clamped}");
    }

    #[test]
    fn malformed_calls_do_not_leak_or_panic() {
        engine_reset_allocator();
        let pointer = engine_alloc(4);
        unsafe {
            std::ptr::copy_nonoverlapping([0xffu8, 0xfe, 0xfd, 0xfc].as_ptr(), pointer, 4);
            let json = read_result(engine_assemble(pointer, 4));
            assert!(json.contains("invalid-call"), "{json}");
        }
        assert!(engine_live_allocations() <= 2);
        engine_reset_allocator();
        assert_eq!(engine_live_allocations(), 0);
    }

    #[test]
    fn commands_without_a_session_report_no_session() {
        engine_reset_allocator();
        let json = read_result(engine_session_state());
        assert!(json.contains("no-session"), "{json}");
        let json = read_result(engine_step());
        assert!(json.contains("no-session"), "{json}");
    }

    #[test]
    fn results_are_replaced_rather_than_accumulated() {
        engine_reset_allocator();
        for _ in 0..50 {
            let _ = read_result(engine_supported_mnemonics());
            assert_eq!(engine_live_allocations(), 1);
        }
        engine_reset_allocator();
        assert_eq!(engine_live_allocations(), 0);
    }
}

#[cfg(test)]
mod allocation_safety_tests {
    use super::*;

    #[test]
    fn rejected_result_deallocation_keeps_ownership_until_replacement() {
        engine_reset_allocator();
        let result = engine_session_state();
        assert_eq!(engine_live_allocations(), 1);
        engine_dealloc(result, 1);
        assert_eq!(engine_live_allocations(), 1);
        let _next = engine_session_state();
        assert_eq!(engine_live_allocations(), 1);
        engine_reset_allocator();
        assert_eq!(engine_live_allocations(), 0);
    }

    #[test]
    fn rejects_bad_lengths_and_unknown_pointers_without_freeing() {
        engine_reset_allocator();
        let ptr = engine_alloc(8);
        engine_dealloc(ptr, 7);
        assert_eq!(engine_live_allocations(), 1);
        assert!(unsafe { read_source(ptr, 7) }.is_none());
        assert!(unsafe { read_source(ptr.wrapping_add(1), 7) }.is_none());
        assert!(unsafe { read_source(std::ptr::dangling::<u8>(), 8) }.is_none());
        engine_dealloc(ptr, 8);
        engine_dealloc(ptr, 8);
        assert_eq!(engine_live_allocations(), 0);
    }
}

/// Assemble and encode source without changing the active execution session.
///
/// # Safety
/// The pointer must describe a registered source allocation.
#[no_mangle]
pub unsafe extern "C" fn engine_encode(pointer: *const u8, length: usize) -> *mut u8 {
    let Some(source) = read_source(pointer, length) else {
        return error_result("source must be valid UTF-8 read from engine_alloc memory");
    };
    let assembly = assemble(&source);
    let Some(program) = &assembly.program else {
        let mut json = serialize::JsonWriter::new();
        json.raw("{").key("success").boolean(false).raw(",");
        json.key("report")
            .raw(&serialize::assembly_json(&assembly))
            .raw("}");
        return store_result(json.finish());
    };
    match crate::encoder::encode(program) {
        Ok(encoded) => store_result(serialize::encoding_json(&encoded)),
        Err(error) => {
            let mut json = serialize::JsonWriter::new();
            json.raw("{").key("success").boolean(false).raw(",");
            json.key("message").string(&error.message).raw(",");
            json.key("address").number(error.address).raw(",");
            json.key("line").number(error.span.line).raw(",");
            json.key("column").number(error.span.column).raw(",");
            json.key("length").number(error.span.length).raw("}");
            store_result(json.finish())
        }
    }
}
