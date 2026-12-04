use assembly_engine::{
    assemble,
    execution::{ExecutionSession, ExecutionStatus},
};

fn session(source: &str) -> ExecutionSession {
    let result = assemble(source);
    assert!(result.succeeded(), "{:?}", result.diagnostics);
    ExecutionSession::new(result.program.unwrap())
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
