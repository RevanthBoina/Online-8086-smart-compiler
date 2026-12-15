use assembly_engine::{
    assemble,
    execution::{ExecutionSession, ExecutionStatus},
};

fn session(source: &str) -> ExecutionSession {
    let result = assemble(source);
    assert!(result.succeeded(), "{:?}", result.diagnostics);
    ExecutionSession::try_new(result.program.unwrap()).unwrap()
}
fn halted(source: &str) -> ExecutionSession {
    let mut s = session(source);
    assert_eq!(s.run(1000), ExecutionStatus::Halted, "{:?}", s.fault());
    s
}
#[test]
fn shifts_and_rotations_use_full_count_and_preserve_zero_count() {
    let s = halted("MOV AX, 8001h\nSHL AX, 1\nHLT");
    assert_eq!(s.registers().ax, 2);
    assert!(s.flags().carry);
    assert!(s.flags().overflow);
    let s = halted("MOV AL, 81h\nMOV CL, 33\nROR AL, CL\nHLT");
    assert_eq!(s.registers().ax, 0xc0);
    assert!(s.flags().carry);
    let s = halted("MOV AX, 8000h\nADD AX, AX\nMOV CL, 0\nSHR AX, CL\nHLT");
    assert_eq!(s.registers().ax, 0);
    assert!(s.flags().carry);
    assert!(s.flags().overflow);
    let s = halted("MOV AL, 80h\nSAR AL, 1\nHLT");
    assert_eq!(s.registers().ax, 0xc0);
    assert!(!s.flags().overflow);
}
#[test]
fn multiplication_and_division_and_fault_atomicity() {
    let s = halted("MOV AL, 0FFh\nMOV BL, 2\nMUL BL\nHLT");
    assert_eq!(s.registers().ax, 510);
    assert!(s.flags().carry && s.flags().overflow);
    let s = halted("MOV AX, 0FFFFh\nMOV BX, 2\nIMUL BX\nHLT");
    assert_eq!((s.registers().dx, s.registers().ax), (0xffff, 0xfffe));
    assert!(!s.flags().carry);
    let s = halted("MOV AX, 0FFF9h\nMOV BL, 3\nIDIV BL\nHLT");
    assert_eq!(s.registers().ax, 0xfffe);
    let mut s = session("MOV AX, 1234h\nMOV DX, 1\nMOV BX, 0\nDIV BX");
    s.run(10);
    assert_eq!(s.status(), ExecutionStatus::Faulted);
    assert_eq!((s.registers().ax, s.registers().dx), (0x1234, 1));
    assert_eq!(s.fault().unwrap().kind(), "division-error");
    assert_eq!(s.fault().unwrap().location().unwrap().line, 4);
    let mut s = session("MOV AX, 8000h\nMOV DX, 0FFFFh\nMOV BX, 0FFFFh\nIDIV BX");
    s.run(10);
    assert_eq!(s.status(), ExecutionStatus::Faulted);
    assert_eq!((s.registers().ax, s.registers().dx), (0x8000, 0xffff));
}
#[test]
fn stack_procedures_and_8086_sp_semantics() {
    let s = halted("MOV SP, 0\nPUSH SP\nPOP BX\nHLT");
    assert_eq!(s.registers().bx, 0xfffe);
    assert_eq!(s.registers().sp, 0);
    assert_eq!(s.memory().read_word(0, 0xfffe), 0xfffe);
    let s = halted("MOV AX, 1234h\nPUSH AX\nPOP SP\nHLT");
    assert_eq!(s.registers().sp, 0x1234);
    let s = halted("PUSH AX\nCALL proc\nHLT\nproc: MOV BX, 7\nRET 2");
    assert_eq!(s.registers().bx, 7);
    assert_eq!(s.registers().sp, 0xfffe);
    assert!(s
        .history()
        .iter()
        .any(|step| !step.memory_changes.is_empty()));
}
#[test]
fn dos_output_termination_and_reset() {
    let mut s = session("MOV DX, OFFSET msg\nMOV AH, 09h\nINT 21h\nMOV AX, 4C00h\nINT 21h\nmsg: DB 'Hello from 8086!$'");
    assert_eq!(s.run(100), ExecutionStatus::Terminated);
    assert_eq!(s.cpu().output, "Hello from 8086!");
    assert_eq!(s.cpu().exit_code, Some(0));
    s.reset();
    assert_eq!(s.cpu().output, "");
    assert_eq!(s.cpu().exit_code, None);
    let mut s = session("MOV AH, 09h\nMOV DX, 0\nINT 21h");
    s.run(10);
    assert_eq!(s.fault().unwrap().kind(), "unterminated-string");
    let mut s = session("INT 10h");
    s.run(1);
    assert_eq!(s.fault().unwrap().kind(), "unsupported-interrupt");
}

#[test]
fn rotation_carry_and_word_memory_shift() {
    let s = halted("MOV AL, 80h\nSHL AL, 1\nMOV BL, 80h\nRCL BL, 1\nHLT");
    assert_eq!(s.registers().bx, 1);
    assert!(s.flags().carry);
    assert!(s.flags().overflow);
    let s = halted("MOV WORD PTR [40h], 8001h\nSHR WORD PTR [40h], 1\nHLT");
    assert_eq!(s.memory().read_word(0, 0x40), 0x4000);
    assert!(s.flags().carry);
    assert!(s.flags().overflow);
    let s = halted("MOV AL, 1\nSHR AL, 1\nMOV BL, 0\nRCR BL, 1\nHLT");
    assert_eq!(s.registers().bx, 0x80);
    assert!(s.flags().overflow);
}

#[test]
fn word_division_and_stack_segment_are_real_memory() {
    let s = halted("MOV DX, 1\nMOV AX, 0\nMOV BX, 2\nDIV BX\nHLT");
    assert_eq!((s.registers().ax, s.registers().dx), (0x8000, 0));
    let s = halted("MOV AX, 1000h\nMOV SS, AX\nMOV SP, 1\nMOV BX, 1234h\nPUSH BX\nPOP CX\nHLT");
    assert_eq!(s.registers().sp, 1);
    assert_eq!(s.registers().cx, 0x1234);
    assert_eq!(s.memory().read_byte(0x1000, 0xffff), 0x34);
    assert_eq!(s.memory().read_byte(0x1000, 0), 0x12);
}

#[test]
fn dos_character_output_and_unimplemented_function_fault() {
    let mut s = session("MOV DL, 41h\nMOV AH, 02h\nINT 21h\nMOV AX, 4C07h\nINT 21h");
    assert_eq!(s.run(10), ExecutionStatus::Terminated);
    assert_eq!(s.cpu().output, "A");
    assert_eq!(s.cpu().exit_code, Some(7));
    let mut s = session("MOV AH, 01h\nINT 21h");
    assert_eq!(s.run(10), ExecutionStatus::WaitingForInput);
    let mut s = session("MOV AH, 0Ch\nINT 21h");
    assert_eq!(s.run(10), ExecutionStatus::Faulted);
    assert_eq!(s.fault().unwrap().kind(), "unsupported-dos-function");
}

#[test]
fn rewind_restores_memory_flags_registers_and_terminal_state() {
    let mut s = session("MOV AX, 0FFFFh\nADD AX, 1\nMOV WORD PTR [40h], 1234h\nHLT");
    assert_eq!(s.run(10), ExecutionStatus::Halted);
    assert!(s.step_back());
    assert_eq!(s.status(), ExecutionStatus::Paused);
    assert!(s.step_back());
    assert_eq!(s.memory().read_word(0, 0x40), 0);
    assert!(s.step_back());
    assert_eq!(s.registers().ax, 0xffff);
    assert!(!s.flags().carry);
    assert_eq!(s.step_count(), 1);
    assert_eq!(s.run(10), ExecutionStatus::Halted);
}

#[test]
fn rewind_output_termination_and_faults() {
    let mut s = session("MOV DL, 41h\nMOV AH, 02h\nINT 21h\nMOV AX, 4C07h\nINT 21h");
    assert_eq!(s.run(10), ExecutionStatus::Terminated);
    assert!(s.step_back());
    assert_eq!(s.cpu().exit_code, None);
    assert_eq!(s.cpu().output, "A");
    assert!(s.step_back());
    assert!(s.step_back());
    assert_eq!(s.cpu().output, "");
    assert_eq!(s.status(), ExecutionStatus::Paused);
    let mut s = session("MOV AX, 1\nDIV BL");
    assert_eq!(s.run(10), ExecutionStatus::Faulted);
    assert!(s.step_back());
    assert_eq!(s.status(), ExecutionStatus::Paused);
    assert!(s.fault().is_none());
    assert_eq!(s.registers().ax, 0);
}

#[test]
fn apply_source_preserves_checkpoint_and_rejects_incompatible_changes() {
    let initial = assemble("MOV AX, 8\nMOV CX, 2\nDIV BL\nHLT\nvalue: DB 7");
    let data_address = initial
        .symbols
        .iter()
        .find(|symbol| symbol.name == "value")
        .unwrap()
        .address;
    let mut s =
        ExecutionSession::try_with_symbols(initial.program.unwrap(), initial.symbols).unwrap();
    assert_eq!(s.run(10), ExecutionStatus::Faulted);
    let ip = s.ip();
    let changed = assemble("MOV AX, 8\nMOV CX, 2\nDIV CL\nHLT\nvalue: DB 7");
    s.apply_program(changed.program.unwrap(), changed.symbols)
        .unwrap();
    assert_eq!(s.ip(), ip);
    assert_eq!(s.registers().ax, 8);
    assert_eq!(s.memory().read_byte(0, data_address), 7); // data location follows code
    assert!(s.fault().is_none());
    assert_eq!(s.run(10), ExecutionStatus::Halted);
    assert_eq!(s.registers().ax, 4);
    assert_eq!(s.history().last().unwrap().source_revision, 1);
    assert!(s.step_back());
    let incompatible = assemble("MOV AX, 8\nMOV CX, 2\nDIV CL\nHLT\nvalue: DB 8");
    let before = (s.ip(), s.registers().ax, s.step_count());
    assert!(s
        .apply_program(incompatible.program.unwrap(), incompatible.symbols)
        .is_err());
    assert_eq!((s.ip(), s.registers().ax, s.step_count()), before);
}

#[test]
fn rewind_is_bounded_by_retained_history() {
    let assembled = assemble("NOP\nNOP\nNOP\nHLT");
    let mut s = ExecutionSession::try_with_history_limit(assembled.program.unwrap(), 2).unwrap();
    s.run(4);
    assert_eq!(s.dropped_history(), 2);
    assert!(s.step_back());
    assert!(s.step_back());
    assert!(!s.step_back());
    assert_eq!(s.step_count(), 2);
}

#[test]
fn rewind_then_edit_future_instruction_preserves_live_memory() {
    let first = assemble("MOV AX, 1\nMOV WORD PTR [20h], AX\nADD AX, 1\nHLT");
    let mut s = ExecutionSession::try_with_symbols(first.program.unwrap(), first.symbols).unwrap();
    s.run(3);
    assert_eq!(s.registers().ax, 2);
    assert!(s.step_back());
    assert_eq!(s.memory().read_word(0, 0x20), 1);
    let edited = assemble("MOV AX, 1\nMOV WORD PTR [20h], AX\nADD AX, 2\nHLT");
    s.apply_program(edited.program.unwrap(), edited.symbols)
        .unwrap();
    assert_eq!(s.step_count(), 2);
    assert_eq!(s.memory().read_word(0, 0x20), 1);
    assert_eq!(s.run(10), ExecutionStatus::Halted);
    assert_eq!(s.registers().ax, 3);
    assert_eq!(s.history()[0].source_revision, 0);
    assert_eq!(s.history().last().unwrap().source_revision, 1);
}

#[test]
fn rewind_from_hard_limit_is_resumable() {
    let mut s = session("again: JMP again");
    assert_eq!(
        s.run(assembly_engine::HARD_STEP_LIMIT),
        ExecutionStatus::StepLimitReached
    );
    assert!(s.step_back());
    assert_eq!(s.status(), ExecutionStatus::Paused);
    assert_eq!(
        s.step_count(),
        u64::from(assembly_engine::HARD_STEP_LIMIT) - 1
    );
    assert!(s.step().is_ok());
}
