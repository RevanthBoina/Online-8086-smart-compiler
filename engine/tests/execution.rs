mod support;

use assembly_engine::execution::{ExecutionSession, ExecutionStatus};
use assembly_engine::instruction::{Mnemonic, Register, ResolvedOperand};
use assembly_engine::CpuStatus;
use assembly_engine::{FaultLocation, RuntimeFault, HARD_STEP_LIMIT};
use support::{halted as halted_session, program, session as start};

#[test]
fn initial_cpu_state_is_documented() {
    let session = start("NOP\nHLT");
    assert_eq!(session.status(), ExecutionStatus::Ready);
    assert_eq!(session.ip(), 0);
    assert_eq!(session.step_count(), 0);
    let registers = session.registers();
    assert_eq!(registers.cs, 0);
    assert_eq!(registers.ds, 0);
    assert_eq!(registers.es, 0);
    assert_eq!(registers.ss, 0);
    assert_eq!(registers.sp, 0xFFFE);
    assert_eq!(session.cpu().status, CpuStatus::Ready);
}

#[test]
fn program_one_sums_three_and_four() {
    let session = halted_session("MOV AX, 3\nADD AX, 4\nHLT");
    assert_eq!(session.registers().ax, 7);
    assert_eq!(session.status(), ExecutionStatus::Halted);
    assert_eq!(session.step_count(), 3);
    assert_eq!(session.history().len(), 3);
}

#[test]
fn program_two_subtracts_and_yields_six() {
    let session = halted_session("MOV AX, 10\nSUB AX, 4\nHLT");
    assert_eq!(session.registers().ax, 6);
}

#[test]
fn program_three_reads_declared_memory() {
    let session = halted_session("value: DB 6\nMOV AL, [value]\nHLT");
    assert_eq!(session.registers().ax, 6);
    assert_eq!(session.memory().read_byte(0, 0), 6);
}

#[test]
fn byte_register_writes_preserve_siblings() {
    let session = halted_session("MOV AX, 1234h\nMOV AL, 56h\nMOV AH, 78h\nMOV BX, AX\nHLT");
    assert_eq!(session.registers().ax, 0x7856);
    assert_eq!(session.registers().bx, 0x7856);
}

#[test]
fn segment_registers_can_be_loaded_except_cs() {
    let session = halted_session("MOV AX, 1234h\nMOV DS, AX\nMOV ES, AX\nMOV SS, AX\nHLT");
    let registers = session.registers();
    assert_eq!(registers.ds, 0x1234);
    assert_eq!(registers.es, 0x1234);
    assert_eq!(registers.ss, 0x1234);
    assert_eq!(registers.cs, 0);
}

#[test]
fn add_sets_carry_zero_parity_and_auxiliary() {
    let session = halted_session("MOV AX, 0FFFFh\nADD AX, 1\nHLT");
    assert_eq!(session.registers().ax, 0);
    let flags = session.flags();
    assert!(flags.carry);
    assert!(flags.zero);
    assert!(flags.parity);
    assert!(flags.auxiliary);
    assert!(!flags.sign);
    assert!(!flags.overflow);
}

#[test]
fn signed_overflow_is_detected_for_add_and_sub() {
    let addition = halted_session("MOV AX, 7FFFh\nADD AX, 1\nHLT");
    assert_eq!(addition.registers().ax, 0x8000);
    assert!(addition.flags().overflow);
    assert!(addition.flags().sign);
    assert!(!addition.flags().carry);

    let subtraction = halted_session("MOV AX, 8000h\nSUB AX, 1\nHLT");
    assert_eq!(subtraction.registers().ax, 0x7FFF);
    assert!(subtraction.flags().overflow);
    assert!(!subtraction.flags().sign);
}

#[test]
fn subtraction_sets_borrow_sign_and_parity() {
    let session = halted_session("MOV AX, 0\nSUB AX, 1\nHLT");
    assert_eq!(session.registers().ax, 0xFFFF);
    let flags = session.flags();
    assert!(flags.carry);
    assert!(flags.sign);
    assert!(flags.auxiliary);
    assert!(flags.parity);
    assert!(!flags.zero);
}

#[test]
fn adc_and_sbb_consume_and_produce_carry() {
    let adc = halted_session("MOV AX, 0FFFFh\nADD AX, 1\nMOV BX, 0\nADC BX, 0\nHLT");
    assert_eq!(adc.registers().bx, 1);
    assert!(!adc.flags().carry);

    let sbb = halted_session("MOV AX, 1\nSUB AX, 2\nMOV BX, 5\nSBB BX, 3\nHLT");
    assert_eq!(sbb.registers().bx, 1);
    assert!(!sbb.flags().carry);
}

#[test]
fn inc_and_dec_preserve_carry() {
    let increment = halted_session("MOV AX, 0FFFFh\nADD AX, 1\nINC AX\nHLT");
    assert_eq!(increment.registers().ax, 1);
    assert!(increment.flags().carry);

    let decrement = halted_session("MOV AX, 0\nSUB AX, 1\nDEC AX\nHLT");
    assert_eq!(decrement.registers().ax, 0xFFFE);
    assert!(decrement.flags().carry);
}

#[test]
fn cmp_only_updates_flags() {
    let session = halted_session("MOV AX, 5\nCMP AX, 7\nHLT");
    assert_eq!(session.registers().ax, 5);
    let flags = session.flags();
    assert!(flags.carry);
    assert!(flags.sign);
    assert!(!flags.zero);
    assert!(!flags.overflow);
}

#[test]
fn not_preserves_all_flags() {
    let mut session = start("MOV AX, 0FFFFh\nADD AX, 1\nNOT AX\nHLT");
    let flags_before = *session.flags();
    assert_eq!(session.step().unwrap().instruction.mnemonic, Mnemonic::Mov);
    assert_eq!(session.step().unwrap().instruction.mnemonic, Mnemonic::Add);
    let flags_after_add = *session.flags();
    let record = session.step().unwrap();
    assert_eq!(record.flags_before, flags_after_add);
    assert_eq!(record.flags_after, flags_after_add);
    assert_eq!(session.registers().ax, 0xFFFF);
    assert_ne!(flags_before, flags_after_add);

    assert_eq!(session.step().unwrap().instruction.mnemonic, Mnemonic::Hlt);
    assert_eq!(session.status(), ExecutionStatus::Halted);
}

#[test]
fn logical_operations_clear_carry_overflow_and_auxiliary() {
    for (operation, expect_zero) in [("AND AX, 0", true), ("OR AX, 0", false), ("XOR AX, AX", true)]
    {
        let session = halted_session(&format!("MOV AX, 7FFFh\nADD AX, 1\n{operation}\nHLT"));
        let flags = session.flags();
        assert!(!flags.carry, "{operation}");
        assert!(!flags.overflow, "{operation}");
        assert!(!flags.auxiliary, "{operation}");
        assert_eq!(flags.zero, expect_zero, "{operation}");
        assert!(flags.parity, "{operation}");
    }
}

#[test]
fn neg_sets_flags_and_zero_negation_clears_carry() {
    let negative = halted_session("MOV AX, 1\nNEG AX\nHLT");
    assert_eq!(negative.registers().ax, 0xFFFF);
    assert!(negative.flags().carry);
    assert!(negative.flags().sign);

    let zero = halted_session("MOV AX, 0\nNEG AX\nHLT");
    assert_eq!(zero.registers().ax, 0);
    assert!(!zero.flags().carry);
    assert!(zero.flags().zero);
}

#[test]
fn byte_operations_use_byte_width_flags() {
    let session = halted_session("MOV AL, 7Fh\nADD AL, 1\nHLT");
    assert_eq!(session.registers().ax, 0x0080);
    assert!(session.flags().overflow);
    assert!(session.flags().sign);
    assert!(!session.flags().carry);
}

#[test]
fn data_is_little_endian_and_direct_memory_uses_ds() {
    let session = halted_session("value: DW 1234h\nMOV AX, [value]\nHLT");
    assert_eq!(session.registers().ax, 0x1234);
    assert_eq!(session.memory().read_byte(0, 0), 0x34);
    assert_eq!(session.memory().read_byte(0, 1), 0x12);
}

#[test]
fn reserved_data_is_zero_filled() {
    let session = halted_session("value: DB 1, ?, 2\nHLT");
    assert_eq!(session.memory().read_byte(0, 0), 1);
    assert_eq!(session.memory().read_byte(0, 1), 0);
    assert_eq!(session.memory().read_byte(0, 2), 2);
    // The HLT that follows the declaration occupies offset 3.
    assert_eq!(session.memory().read_byte(0, 3), 0xf4);
    assert_eq!(session.memory().read_byte(0, 4), 0);
}

#[test]
fn bp_relative_memory_defaults_to_ss() {
    let session = halted_session("MOV BP, 10h\nMOV WORD PTR [BP+2], 1234h\nMOV AX, [BP+2]\nHLT");
    assert_eq!(session.registers().ax, 0x1234);
    assert_eq!(session.memory().read_byte(0, 0x12), 0x34);
    assert_eq!(session.memory().read_byte(0, 0x13), 0x12);
}

#[test]
fn base_plus_index_addresses_work() {
    let session =
        halted_session("MOV BX, 10h\nMOV SI, 2\nMOV BYTE PTR [BX+SI], 7\nMOV AL, [BX+SI]\nHLT");
    assert_eq!(session.registers().ax, 7);
    assert_eq!(session.memory().read_byte(0, 0x12), 7);
}

#[test]
fn word_access_wraps_the_offset() {
    let session = halted_session("MOV WORD PTR [0FFFFh], 1234h\nHLT");
    assert_eq!(session.memory().read_physical_byte(0xFFFF), 0x34);
    assert_eq!(session.memory().read_physical_byte(0x0000), 0x12);
}

#[test]
fn physical_addresses_wrap_at_one_megabyte() {
    let session = halted_session("MOV AX, 0FFFFh\nMOV DS, AX\nMOV BYTE PTR [20h], 7\nHLT");
    assert_eq!(session.memory().read_physical_byte(0x10), 7);
    assert_eq!(session.memory().read_physical_byte(0x20), 0);
}

#[test]
fn direct_jump_skips_fall_through_code() {
    let session = halted_session("JMP target\nMOV AX, 1\ntarget: MOV AX, 2\nHLT");
    assert_eq!(session.registers().ax, 2);
}

#[test]
fn conditional_jump_conditions_are_exact() {
    fn takes(prefix: &str, jump: &str, taken: bool) {
        let source = format!("{prefix}\n{jump} target\nMOV BX, 1\nHLT\ntarget:\nMOV BX, 2\nHLT");
        let session = halted_session(&source);
        assert_eq!(session.registers().bx, if taken { 2 } else { 1 }, "{jump} after {prefix}");
    }

    takes("MOV AX, 1\nCMP AX, 1", "JE", true);
    takes("MOV AX, 1\nCMP AX, 1", "JNE", false);
    takes("MOV AX, 1\nCMP AX, 1", "JZ", true);
    takes("MOV AX, 1\nCMP AX, 1", "JNZ", false);

    takes("MOV AX, 2\nCMP AX, 1", "JA", true);
    takes("MOV AX, 2\nCMP AX, 1", "JNBE", true);
    takes("MOV AX, 2\nCMP AX, 1", "JBE", false);
    takes("MOV AX, 2\nCMP AX, 1", "JNA", false);

    takes("MOV AX, 1\nCMP AX, 2", "JB", true);
    takes("MOV AX, 1\nCMP AX, 2", "JC", true);
    takes("MOV AX, 1\nCMP AX, 2", "JNAE", true);
    takes("MOV AX, 1\nCMP AX, 2", "JAE", false);
    takes("MOV AX, 1\nCMP AX, 2", "JNB", false);
    takes("MOV AX, 1\nCMP AX, 2", "JNC", false);

    takes("MOV AX, 1\nCMP AX, 1", "JBE", true);
    takes("MOV AX, 1\nCMP AX, 1", "JAE", true);
    takes("MOV AX, 1\nCMP AX, 1", "JGE", true);

    takes("MOV AX, 2\nCMP AX, 1", "JG", true);
    takes("MOV AX, 2\nCMP AX, 1", "JNLE", true);
    takes("MOV AX, 2\nCMP AX, 1", "JLE", false);
    takes("MOV AX, 2\nCMP AX, 1", "JNG", false);

    takes("MOV AX, 1\nCMP AX, 2", "JL", true);
    takes("MOV AX, 1\nCMP AX, 2", "JNGE", true);
    takes("MOV AX, 1\nCMP AX, 2", "JLE", true);
    takes("MOV AX, 1\nCMP AX, 2", "JGE", false);
    takes("MOV AX, 1\nCMP AX, 2", "JNL", false);

    takes("MOV AX, 0\nCMP AX, 0", "JP", true);
    takes("MOV AX, 0\nCMP AX, 0", "JPE", true);
    takes("MOV AX, 1\nOR AL, 0", "JNP", true);
    takes("MOV AX, 1\nOR AL, 0", "JPO", true);
    takes("MOV AX, 0\nCMP AX, 0", "JNP", false);

    takes("MOV AX, 7FFFh\nADD AX, 1", "JO", true);
    takes("MOV AX, 7FFFh\nADD AX, 1", "JNO", false);
    takes("MOV AX, 0\nSUB AX, 1", "JS", true);
    takes("MOV AX, 0\nSUB AX, 1", "JNS", false);
}

#[test]
fn jcxz_branches_only_when_cx_is_zero() {
    let zero = halted_session("MOV CX, 0\nJCXZ target\nMOV AX, 1\nHLT\ntarget: MOV AX, 2\nHLT");
    assert_eq!(zero.registers().ax, 2);

    let non_zero = halted_session("MOV CX, 1\nJCXZ target\nMOV AX, 1\nHLT\ntarget: MOV AX, 2\nHLT");
    assert_eq!(non_zero.registers().ax, 1);
}

#[test]
fn loop_counts_down_without_changing_flags() {
    let mut session = start("MOV CX, 3\nMOV AX, 0\nagain: INC AX\nLOOP again\nHLT");
    // INC leaves ZF clear; LOOP must not alter it.
    while session.status() != ExecutionStatus::Halted {
        session.step().unwrap();
    }
    assert_eq!(session.registers().ax, 3);
    assert_eq!(session.registers().cx, 0);
    assert!(!session.flags().zero);
}

#[test]
fn loope_and_loopne_have_their_documented_zero_flag_conditions() {
    let loope = halted_session("MOV CX, 3\nMOV AX, 0\nagain: INC AX\nCMP AX, AX\nLOOPE again\nHLT");
    assert_eq!(loope.registers().ax, 3);
    assert_eq!(loope.registers().cx, 0);

    let loopne = halted_session("MOV CX, 3\nMOV AX, 0\nagain: INC AX\nLOOPNE again\nHLT");
    assert_eq!(loopne.registers().ax, 3);
    assert_eq!(loopne.registers().cx, 0);

    let loopz = halted_session("MOV CX, 1\nMOV AX, 0\nagain: CMP AX, AX\nLOOPZ again\nHLT");
    assert_eq!(loopz.registers().cx, 0);
}

#[test]
fn step_records_capture_registers_flags_ip_and_memory_changes() {
    let mut session = start("MOV AX, 1\nMOV WORD PTR [20h], 1234h\nHLT");
    let first = session.step().unwrap();
    assert_eq!(first.instruction.mnemonic, Mnemonic::Mov);
    assert_eq!(first.address, 0);
    assert_eq!(first.ip_before, 0);
    assert_eq!(first.ip_after, 3);
    assert_eq!(first.registers_before.ax, 0);
    assert_eq!(first.registers_after.ax, 1);
    assert_eq!(first.flags_before, first.flags_after);
    assert!(first.memory_changes.is_empty());

    let second = session.step().unwrap();
    assert_eq!(second.address, 3);
    assert_eq!(second.registers_before, second.registers_after);
    assert_eq!(second.memory_changes.len(), 2);
    assert_eq!(second.memory_changes[0].address, 0x20);
    // Nothing was loaded at 0x20, so the store's "before" value is zero.
    assert_eq!(second.memory_changes[0].before, 0);
    assert_eq!(second.memory_changes[0].after, 0x34);
    assert_eq!(second.memory_changes[1].address, 0x21);
    assert_eq!(second.memory_changes[1].after, 0x12);

    // The store is six bytes, so the HLT that follows it is the last
    // instruction; running the rest of the program reaches it.
    assert_eq!(session.run(10), ExecutionStatus::Halted);
    assert!(session.fault().is_none());
    let last = session.last_record().expect("the HLT");
    assert_eq!(last.instruction.mnemonic, Mnemonic::Hlt);
}

#[test]
fn stepping_a_halted_program_reports_the_finished_state() {
    let mut session = start("MOV AX, 1\nHLT");
    session.step().unwrap();
    assert_eq!(session.step().unwrap().instruction.mnemonic, Mnemonic::Hlt);
    assert_eq!(session.status(), ExecutionStatus::Halted);
    assert_eq!(session.step().unwrap_err().kind(), "execution-finished");
    assert_eq!(session.status(), ExecutionStatus::Halted);
}

#[test]
fn unsupported_interrupt_faults_explicitly() {
    let mut session = start("INT 10h");
    let fault = session.step().unwrap_err();
    assert_eq!(fault.kind(), "unsupported-interrupt");
    assert_eq!(fault.location().unwrap().line, 1);
    assert!(session.step().is_err());
}

#[test]
fn jumps_into_data_or_invalid_offsets_fault() {
    let mut data = start("JMP data\nMOV AX, 1\ndata: DB 0");
    assert_eq!(data.run(10), ExecutionStatus::Faulted);
    assert!(matches!(data.fault(), Some(RuntimeFault::InstructionPointerInData { .. })));

    let mut invalid = start("JMP 100h");
    assert_eq!(invalid.run(10), ExecutionStatus::Faulted);
    assert_eq!(
        invalid.fault(),
        Some(&RuntimeFault::InvalidInstructionPointer { ip: 0x0100, location: None })
    );
}

#[test]
fn bounded_runs_pause_and_stay_resumable() {
    let mut session = start("again: JMP again");
    assert_eq!(session.run(5), ExecutionStatus::Paused);
    assert_eq!(session.step_count(), 5);
    assert!(session.status().is_resumable());

    // A bounded run does not end the session: stepping continues from the IP.
    let record = session.step().expect("step resumes a paused session");
    assert_eq!(record.address, 0);
    assert_eq!(session.step_count(), 6);

    // And so does another bounded run.
    assert_eq!(session.run(2), ExecutionStatus::Paused);
    assert_eq!(session.step_count(), 8);

    let mut empty = start("HLT");
    assert_eq!(empty.run(0), ExecutionStatus::Paused);
    assert_eq!(empty.step_count(), 0);
    assert_eq!(empty.step().unwrap().instruction.mnemonic, Mnemonic::Hlt);

    let mut halted_session = start("HLT");
    assert_eq!(halted_session.run(1), ExecutionStatus::Halted);
    assert_eq!(halted_session.step(), Err(RuntimeFault::ExecutionFinished));
    // HLT is terminal: running again keeps reporting Halted.
    assert_eq!(halted_session.run(10), ExecutionStatus::Halted);
    assert_eq!(halted_session.step_count(), 1);
}

#[test]
fn the_hard_limit_is_independent_of_the_caller_budget() {
    let mut session = start("again: JMP again");
    assert_eq!(session.run(1_500_000), ExecutionStatus::StepLimitReached);
    assert_eq!(session.step_count(), u64::from(HARD_STEP_LIMIT));
    assert_eq!(session.step(), Err(RuntimeFault::StepLimitExceeded));
    assert!(!session.status().is_resumable());
}

#[test]
fn reset_creates_a_fresh_session() {
    let mut session = start("MOV AX, 5\nHLT");
    session.run(1_000);
    assert_eq!(session.registers().ax, 5);
    assert_eq!(session.status(), ExecutionStatus::Halted);

    session.reset();
    assert_eq!(session.status(), ExecutionStatus::Ready);
    assert_eq!(session.registers().ax, 0);
    assert_eq!(session.ip(), 0);
    assert_eq!(session.step_count(), 0);
    assert!(session.history().is_empty());
    assert!(session.fault().is_none());

    assert_eq!(session.run(1_000), ExecutionStatus::Halted);
    assert_eq!(session.registers().ax, 5);
}

#[test]
fn history_is_bounded_and_counts_dropped_records() {
    let program = program("again: JMP again");
    let mut session = ExecutionSession::with_history_limit(program, 4);
    session.run(10);
    assert_eq!(session.history_limit(), 4);
    assert_eq!(session.history_len(), 4);
    assert_eq!(session.dropped_history(), 6);
    // The retained window is the most recent instructions.
    let history = session.history();
    let addresses: Vec<u16> = history.iter().map(|record| record.address).collect();
    assert_eq!(addresses, vec![0, 0, 0, 0]);
}

#[test]
fn step_records_expose_register_and_flag_deltas() {
    let mut session = start("MOV AX, 0FFFFh\nADD AX, 1\nHLT");
    session.step().unwrap();
    let record = session.step().unwrap();
    assert_eq!(record.register_changes().len(), 1);
    assert_eq!(record.register_changes()[0].register, "AX");
    assert_eq!(record.register_changes()[0].before, 0xFFFF);
    assert_eq!(record.register_changes()[0].after, 0);
    let flags: Vec<&str> = record.flag_changes().iter().map(|change| change.flag).collect();
    assert!(flags.contains(&"CF"));
    assert!(flags.contains(&"ZF"));
}

#[test]
fn runtime_faults_carry_source_locations() {
    let mut session = start("MOV AX, 1\nDIV BL");
    let fault = session.step().and_then(|_| session.step()).unwrap_err();
    assert_eq!(fault.location(), Some(FaultLocation::new(2, 1, 6)));
    let mut again = start("MOV AX, 1\nDIV BL");
    again.run(10);
    assert_eq!(again.fault().and_then(|fault| fault.location()), Some(FaultLocation::new(2, 1, 6)));
}

#[test]
fn writing_cs_is_rejected_even_if_a_program_is_constructed_manually() {
    // `MOV CS, AX` cannot be assembled, so the program is built by hand. The
    // bytes still encode `MOV BX, AX`; what stops execution is the IR.
    let mut program = program("MOV AX, 1\nHLT");
    program.instructions[0].mnemonic = Mnemonic::Mov;
    program.instructions[0].operands.clear();
    program.instructions[0].operands.push(ResolvedOperand::Register(Register::Cs));
    program.instructions[0].operands.push(ResolvedOperand::Register(Register::Ax));
    program.instructions[0].size = 2;
    let mut session = ExecutionSession::new(program);
    assert_eq!(
        session.step(),
        Err(RuntimeFault::InvalidRegisterWrite { register: Register::Cs, location: None })
    );
    assert_eq!(session.status(), ExecutionStatus::Faulted);
}

#[test]
fn malformed_constructed_addressing_is_rejected_without_panicking() {
    // A hand-built program whose effective address cannot be encoded is an
    // error from the fallible constructor, never a panic.
    let mut program = program("MOV AX, [BX]\nHLT");
    if let ResolvedOperand::Memory { base, .. } = &mut program.instructions[0].operands[1] {
        *base = Some(Register::Ax);
    } else {
        panic!("expected memory operand");
    }
    let error = ExecutionSession::try_new(program).expect_err("invalid effective address");
    assert!(error.contains("invalid effective address"), "{error}");
}

#[test]
fn instruction_bytes_come_from_memory() {
    // The step reports the bytes the BIU actually fetched, so the Machine
    // panel, the Memory panel and the history all agree.
    let mut session = start("MOV AX, 1234h\nHLT");
    let first = session.step().unwrap();
    assert_eq!(first.bytes, vec![0xb8, 0x34, 0x12]);
    assert_eq!(first.instruction.size, 3);
    assert!(!first.prefetched);
    assert_eq!(session.memory().read_byte(0, 0), 0xb8);
}

#[test]
fn jumping_into_the_middle_of_an_instruction_faults() {
    // JMP 1 lands inside the second instruction, so the jump itself succeeds
    // and the *next* fetch faults.
    let mut session = start("JMP 1\nMOV AX, 1234h");
    session.step().expect("the jump executes");
    let fault = session.step().unwrap_err();
    assert_eq!(fault.kind(), "misaligned-instruction-pointer");
    assert_eq!(session.status(), ExecutionStatus::Faulted);
    assert!(fault.message().contains("inside the instruction"));

    // Landing on a data declaration is reported separately.
    let mut session = start("JMP 3\nvalue: DB 1");
    session.step().expect("the jump executes");
    let fault = session.step().unwrap_err();
    assert_eq!(fault.kind(), "instruction-pointer-in-data");
}

#[test]
fn self_modifying_code_is_fetched_not_reinterpreted() {
    // The store rewrites the low immediate byte of `patch: MOV CL, 1`; the
    // instruction that then executes was fetched *after* the store, so it
    // decodes the patched byte.
    let mut session = start("MOV BYTE PTR [patched+1], 9\npatched: MOV CL, 1\nHLT");
    session.run(3);
    assert_eq!(session.status(), ExecutionStatus::Halted);
    assert_eq!(session.registers().cx & 0xff, 9);
    // The store is five bytes (C6 06 lo hi 09), so `patched` is at offset 5 and
    // `MOV CL, 1` is B1 09: offset 5 holds the opcode and offset 6 the patched
    // immediate.
    assert_eq!(session.memory().read_byte(0, 6), 9);
    assert_eq!(session.memory().read_byte(0, 5), 0xb1);
}

#[test]
fn applying_edits_to_a_halted_program_still_works() {
    // HLT leaves IP one past the last instruction; the checkpoint check must
    // accept that, otherwise "Apply Changes & Reset" could never work.
    let mut session = halted_session("MOV AX, 3\nADD AX, 4\nHLT");
    assert_eq!(session.ip(), 8);
    let edited = program("MOV AX, 3\nADD AX, 5\nHLT");
    session.apply_program(edited, Vec::new()).unwrap();
    // Attaching edited source reopens the checkpoint.
    assert_eq!(session.status(), ExecutionStatus::Paused);
    session.reset();
    assert_eq!(session.status(), ExecutionStatus::Ready);
    session.run(10);
    assert_eq!(session.registers().ax, 8);
}

#[test]
fn patched_instructions_are_flagged_in_the_step_record() {
    let mut session = start("MOV BYTE PTR [target+1], 9\ntarget: MOV CL, 1\nHLT");
    session.run(3);
    let history = session.history();
    let patched = history
        .iter()
        .find(|record| record.instruction.mnemonic == Mnemonic::Mov && record.address == 5)
        .expect("the patched MOV");
    assert!(patched.prefetched);
    assert_eq!(patched.bytes, vec![0xb1, 0x09]);
}
