//! ABI v4 compatibility tests.
//!
//! These exercise the exported WebAssembly-facing functions exactly the way the
//! browser does: allocate a block, write UTF-8 source into it, call a command,
//! read the length-prefixed JSON payload, and free it.

use assembly_engine::wasm::{
    engine_alloc, engine_assemble, engine_clear_session, engine_continue, engine_dealloc,
    engine_hard_step_limit, engine_history, engine_live_allocations, engine_memory_size,
    engine_read_memory, engine_reset, engine_reset_allocator, engine_run, engine_session_state,
    engine_set_history_limit, engine_step, engine_submit_input, engine_supported_mnemonics,
    JSON_HEADER_BYTES,
};

/// Minimal JSON field reader, so the tests do not depend on a JSON crate.
fn field<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\":");
    let start = json.find(&needle)? + needle.len();
    let rest = &json[start..];
    let end = rest.find([',', '}', ']']).unwrap_or(rest.len());
    Some(rest[..end].trim_matches('"'))
}

fn number(json: &str, key: &str) -> i64 {
    field(json, key)
        .unwrap_or_else(|| panic!("missing field {key} in {json}"))
        .parse()
        .unwrap_or_else(|_| panic!("field {key} is not a number in {json}"))
}

fn read_result(pointer: *mut u8) -> String {
    assert!(!pointer.is_null(), "engine returned a null pointer");
    // Safety: every command returns a header followed by UTF-8 JSON.
    unsafe {
        let mut header = [0u8; JSON_HEADER_BYTES];
        std::ptr::copy_nonoverlapping(pointer, header.as_mut_ptr(), JSON_HEADER_BYTES);
        let length = u32::from_le_bytes(header) as usize;
        let bytes = std::slice::from_raw_parts(pointer.add(JSON_HEADER_BYTES), length);
        String::from_utf8(bytes.to_vec()).expect("payload is UTF-8")
    }
}

/// Assemble through the real exported boundary and free the source block.
fn assemble(source: &str) -> String {
    let bytes = source.as_bytes();
    let pointer = engine_alloc(bytes.len());
    assert!(!pointer.is_null());
    // Safety: `engine_alloc` reserved `bytes.len()` writable bytes.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer, bytes.len());
        let json = read_result(engine_assemble(pointer, bytes.len()));
        engine_dealloc(pointer, bytes.len());
        json
    }
}

#[test]
fn abi_version_is_v2() {
    assert_eq!(assembly_engine::engine_abi_version(), 4);
    assert_eq!(engine_hard_step_limit(), 1_000_000);
    assert_eq!(engine_memory_size(), 0x10_0000);
}

#[test]
fn module_loads_and_reports_supported_mnemonics() {
    engine_reset_allocator();
    let json = read_result(engine_supported_mnemonics());
    assert!(json.contains("\"MOV\""), "{json}");
    assert!(json.contains("\"HLT\""), "{json}");
    assert!(json.contains("\"SHL\""), "{json}");
    engine_reset_allocator();
}

#[test]
fn source_reaches_the_rust_assembler() {
    engine_reset_allocator();
    let json = assemble("MOV AX, 5\nMOV BX, 10\nADD AX, BX\nMOV CX, AX\nHLT");
    assert_eq!(field(&json, "success"), Some("true"), "{json}");
    assert_eq!(number(&json, "instructionCount"), 5);
    assert_eq!(number(&json, "errorCount"), 0);
    let program = field(&json, "entry").expect("entry");
    assert_eq!(program, "0");
    // Addresses and source lines come from the real assembler layout.
    assert!(
        json.contains("{\"address\":0,\"size\":3,\"mnemonic\":\"MOV\",\"text\":\"MOV\",\"line\":1,\"column\":1,\"length\":9}"),
        "{json}"
    );
}

#[test]
fn invalid_source_returns_real_diagnostics() {
    engine_reset_allocator();
    let json = assemble("MOV AX, [");
    assert_eq!(field(&json, "success"), Some("false"), "{json}");
    assert!(json.contains("\"code\":\"E2"), "{json}");
    assert_eq!(field(&json, "line"), Some("1"));
    // A failed assembly must not leave a session behind.
    let state = read_result(engine_session_state());
    assert!(state.contains("no-session"), "{state}");

    let json = assemble("MOV AX, NOPE");
    assert!(json.contains("\"code\":\"E4001\""), "{json}");

    let unsupported = assemble("XCHG AX, BX");
    assert!(unsupported.contains("\"success\":false"), "{unsupported}");
    assert!(
        unsupported.contains("\"code\":\"E3002\"") || unsupported.contains("\"code\":\"E3009\""),
        "{unsupported}"
    );
}

#[test]
fn valid_source_creates_a_ready_session() {
    engine_reset_allocator();
    assemble("MOV AX, 5\nHLT");
    let state = read_result(engine_session_state());
    assert_eq!(field(&state, "status"), Some("ready"), "{state}");
    assert_eq!(number(&state, "ip"), 0);
    assert_eq!(number(&state, "stepCount"), 0);
    assert_eq!(number(&state, "ax"), 0);
    // SP starts at FFFEh, matching the Rust CPU.
    assert_eq!(number(&state, "sp"), 0xFFFE);
    assert_eq!(field(&state, "fault"), Some("null"));
}

#[test]
fn step_returns_the_actual_instruction_result() {
    engine_reset_allocator();
    assemble("MOV AX, 5\nADD AX, 10\nHLT");

    let first = read_result(engine_step());
    assert_eq!(number(&first, "ax"), 5);
    assert_eq!(number(&first, "ip"), 3);
    assert_eq!(field(&first, "status"), Some("running"));
    assert!(
        first.contains(
            "\"lastStep\":{\"address\":0,\"ipBefore\":0,\"ipAfter\":3,\"mnemonic\":\"MOV\""
        ),
        "{first}"
    );
    assert!(
        first.contains("\"registerChanges\":[{\"register\":\"AX\",\"before\":0,\"after\":5}]"),
        "{first}"
    );

    let second = read_result(engine_step());
    assert_eq!(number(&second, "ax"), 15);
    assert!(second.contains("\"ipBefore\":3,\"ipAfter\":7"), "{second}");
}

#[test]
fn run_executes_multiple_instructions_and_halts() {
    engine_reset_allocator();
    assemble("MOV AX, 5\nMOV BX, 10\nADD AX, BX\nMOV CX, AX\nHLT");
    let state = read_result(engine_run(100));
    assert_eq!(field(&state, "status"), Some("halted"), "{state}");
    assert_eq!(number(&state, "ax"), 0x000F);
    assert_eq!(number(&state, "bx"), 0x000A);
    assert_eq!(number(&state, "cx"), 0x000F);
    assert_eq!(number(&state, "stepCount"), 5);
    assert_eq!(field(&state, "resumable"), Some("false"));
}

#[test]
fn flags_match_the_rust_engine() {
    engine_reset_allocator();
    assemble("MOV AX, 0FFFFh\nADD AX, 1\nHLT");
    let state = read_result(engine_run(100));
    assert!(
        state.contains(
            "\"flags\":{\"cf\":true,\"pf\":true,\"af\":true,\"zf\":true,\"sf\":false,\"of\":false,\"if\":false,\"df\":false,\"tf\":false}"
        ),
        "{state}"
    );
}

#[test]
fn memory_reads_return_actual_memory_values() {
    engine_reset_allocator();
    assemble("value: DW 1234h\nMOV AX, [value]\nHLT");
    let window = read_result(engine_read_memory(0, 4));
    assert!(window.contains("\"bytes\":[52,18,139,6]"), "{window}");
    assert_eq!(number(&window, "address"), 0);
    assert_eq!(number(&window, "memorySize"), 0x10_0000);
    let state = read_result(engine_run(100));
    assert_eq!(number(&state, "ax"), 0x1234);
}

#[test]
fn runtime_faults_are_propagated_with_source_locations() {
    engine_reset_allocator();
    assemble("MOV AX, 1\nDIV BL");
    let state = read_result(engine_run(10));
    assert_eq!(field(&state, "status"), Some("faulted"), "{state}");
    assert_eq!(field(&state, "kind"), Some("division-error"), "{state}");
    assert!(state.contains("\"line\":{\"line\":2"), "{state}");
    assert_eq!(field(&state, "resumable"), Some("false"));

    // Faults are sticky.
    let again = read_result(engine_step());
    assert_eq!(field(&again, "status"), Some("faulted"), "{again}");
    assert_eq!(number(&again, "stepCount"), 1);
}

#[test]
fn bounded_runs_pause_and_resume_through_the_boundary() {
    engine_reset_allocator();
    assemble("again: JMP again");
    let state = read_result(engine_run(3));
    assert_eq!(field(&state, "status"), Some("paused"), "{state}");
    assert_eq!(number(&state, "stepCount"), 3);
    assert_eq!(field(&state, "resumable"), Some("true"));

    let stepped = read_result(engine_step());
    assert_eq!(number(&stepped, "stepCount"), 4);
    assert_eq!(field(&stepped, "status"), Some("running"));

    let continued = read_result(engine_run(2));
    assert_eq!(number(&continued, "stepCount"), 6);
    assert_eq!(field(&continued, "status"), Some("paused"));
}

#[test]
fn continue_runs_to_halt() {
    engine_reset_allocator();
    assemble("MOV CX, 3\nMOV AX, 0\nagain: INC AX\nLOOP again\nHLT");
    let state = read_result(engine_continue());
    assert_eq!(field(&state, "status"), Some("halted"), "{state}");
    assert_eq!(number(&state, "ax"), 3);
    assert_eq!(number(&state, "cx"), 0);
}

#[test]
fn reset_creates_a_clean_execution_state() {
    engine_reset_allocator();
    assemble("MOV AX, 5\nADD AX, 10\nHLT");
    read_result(engine_run(2));
    let state = read_result(engine_reset());
    assert_eq!(field(&state, "status"), Some("ready"), "{state}");
    assert_eq!(number(&state, "ax"), 0);
    assert_eq!(number(&state, "ip"), 0);
    assert_eq!(number(&state, "stepCount"), 0);
    assert_eq!(number(&state, "historyLength"), 0);

    // The program is still loaded, so it can run again.
    let rerun = read_result(engine_run(100));
    assert_eq!(number(&rerun, "ax"), 15);
    assert_eq!(field(&rerun, "status"), Some("halted"));
}

#[test]
fn history_reports_bounded_step_records() {
    engine_reset_allocator();
    assemble("MOV AX, 5\nADD AX, 10\nHLT");
    read_result(engine_run(100));
    let history = read_result(engine_history());
    assert_eq!(number(&history, "historyLimit"), 256);
    assert_eq!(number(&history, "droppedHistory"), 0);
    assert_eq!(history.matches("\"mnemonic\"").count(), 3);
    assert!(
        history.contains("\"ipBefore\":0,\"ipAfter\":3"),
        "{history}"
    );
    assert!(history.contains("\"memoryChanges\":[]"), "{history}");
}

#[test]
fn memory_change_highlighting_is_available_for_history() {
    engine_reset_allocator();
    assemble("MOV WORD PTR [20h], 1234h\nHLT");
    let state = read_result(engine_step());
    assert!(
        state.contains("\"memoryChanges\":[{\"address\":32,\"before\":0,\"after\":52},{\"address\":33,\"before\":0,\"after\":18}]"),
        "{state}"
    );
}

#[test]
fn history_limit_is_configurable_and_bounded() {
    engine_reset_allocator();
    assemble("again: JMP again");
    let state = read_result(engine_run(20));
    assert_eq!(number(&state, "historyLength"), 20);
    let trimmed = read_result(engine_set_history_limit(8));
    assert_eq!(number(&trimmed, "historyLimit"), 8);
    assert_eq!(number(&trimmed, "historyLength"), 8);
    assert!(number(&trimmed, "droppedHistory") >= 12);
    let clamped = read_result(engine_set_history_limit(0));
    assert_eq!(number(&clamped, "historyLimit"), 1);
    let clamped = read_result(engine_set_history_limit(99_999));
    assert_eq!(number(&clamped, "historyLimit"), 4096);
}

#[test]
fn clearing_a_session_is_reported() {
    engine_reset_allocator();
    assemble("MOV AX, 1\nHLT");
    let cleared = read_result(engine_clear_session());
    assert!(cleared.contains("no-session"), "{cleared}");
    let state = read_result(engine_session_state());
    assert!(state.contains("no-session"), "{state}");
}

#[test]
fn the_boundary_does_not_leak_allocations() {
    engine_reset_allocator();
    for step in 0..20 {
        assemble(if step % 2 == 0 {
            "MOV AX, 5\nHLT"
        } else {
            "NOPE"
        });
        read_result(engine_session_state());
        read_result(engine_read_memory(0, 32));
        read_result(engine_history());
        assert!(
            engine_live_allocations() <= 1,
            "only the current result buffer may stay alive: {}",
            engine_live_allocations()
        );
    }
    engine_reset_allocator();
    assert_eq!(engine_live_allocations(), 0);
}

#[test]
fn encoding_is_non_mutating_and_reports_binary() {
    use assembly_engine::wasm::engine_encode;
    engine_reset_allocator();
    let _ = assemble("MOV AX, 1234h\nHLT");
    let before = read_result(engine_session_state());
    let source =
        b"MOV AX, 1234h\nMOV BX, AX\nADD AX, BX\nHLT\nvalue: DB 0ABh, 0CDh\nwordval: DW 1234h";
    let ptr = engine_alloc(source.len());
    let output = unsafe {
        std::ptr::copy_nonoverlapping(source.as_ptr(), ptr, source.len());
        let output = read_result(engine_encode(ptr, source.len()));
        engine_dealloc(ptr, source.len());
        output
    };
    assert!(
        output.contains("\"hex\":\"B8341289C301D8F4ABCD3412\""),
        "{output}"
    );
    assert_eq!(before, read_result(engine_session_state()));
    engine_reset_allocator();
}

#[test]
fn pipeline_state_and_interactive_input_cross_the_wasm_boundary() {
    engine_reset_allocator();
    assemble("MOV AH, 01h\nINT 21h\nHLT");
    let waiting = read_result(engine_run(10));
    assert!(
        waiting.contains("\"status\":\"waiting-for-input\""),
        "{waiting}"
    );
    assert!(waiting.contains("\"pipeline\":{"), "{waiting}");
    assert!(waiting.contains("\"capacity\":6"), "{waiting}");
    assert!(
        waiting.contains("\"pendingInput\":{\"kind\":\"char-echo\""),
        "{waiting}"
    );
    let input = b"Q";
    let ptr = engine_alloc(input.len());
    let resumed = unsafe {
        std::ptr::copy_nonoverlapping(input.as_ptr(), ptr, input.len());
        let output = read_result(engine_submit_input(ptr, input.len()));
        engine_dealloc(ptr, input.len());
        output
    };
    assert!(resumed.contains("\"al\":81"), "{resumed}");
    assert!(resumed.contains("\"output\":\"Q\""), "{resumed}");
    assert!(resumed.contains("\"pendingInput\":null"), "{resumed}");
    let done = read_result(engine_run(10));
    assert!(done.contains("\"status\":\"halted\""), "{done}");
    engine_reset_allocator();
    assert_eq!(engine_live_allocations(), 0);
}
