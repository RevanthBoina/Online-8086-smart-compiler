use assembly_engine::assemble;
use assembly_engine::execution::{ExecutionSession, ExecutionStatus};
use assembly_engine::instruction::{AssembledProgram, Mnemonic, Register, ResolvedOperand};
use assembly_engine::CpuStatus;
use assembly_engine::{FaultLocation, RuntimeFault, HARD_STEP_LIMIT};

fn program(source: &str) -> AssembledProgram {
    let result = assemble(source);
    assert!(
        result.succeeded(),
        "expected successful assembly, diagnostics: {:#?}",
        result.diagnostics
    );
    result.program.expect("program")
}

fn start(source: &str) -> ExecutionSession {
    ExecutionSession::new(program(source))
}

fn halted(source: &str) -> ExecutionSession {
    let mut session = start(source);
    assert_eq!(session.run(1_000), ExecutionStatus::Halted);
    session
}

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
    let session = halted("MOV AX, 3\nADD AX, 4\nHLT");
    assert_eq!(session.registers().ax, 7);
    assert_eq!(session.status(), ExecutionStatus::Halted);
    assert_eq!(session.step_count(), 3);
    assert_eq!(session.history().len(), 3);
}

#[test]
fn program_two_subtracts_and_yields_six() {
    let session = halted("MOV AX, 10\nSUB AX, 4\nHLT");
    assert_eq!(session.registers().ax, 6);
}

#[test]
fn program_three_reads_declared_memory() {
    let session = halted("value: DB 6\nMOV AL, [value]\nHLT");
    assert_eq!(session.registers().ax, 6);
    assert_eq!(session.memory().read_byte(0, 0), 6);
}

#[test]
fn byte_register_writes_preserve_siblings() {
    let session = halted("MOV AX, 1234h\nMOV AL, 56h\nMOV AH, 78h\nMOV BX, AX\nHLT");
    assert_eq!(session.registers().ax, 0x7856);
    assert_eq!(session.registers().bx, 0x7856);
}

#[test]
fn segment_registers_can_be_loaded_except_cs() {
    let session = halted("MOV AX, 1234h\nMOV DS, AX\nMOV ES, AX\nMOV SS, AX\nHLT");
    let registers = session.registers();
    assert_eq!(registers.ds, 0x1234);
    assert_eq!(registers.es, 0x1234);
    assert_eq!(registers.ss, 0x1234);
    assert_eq!(registers.cs, 0);
}

#[test]
fn add_sets_carry_zero_parity_and_auxiliary() {
    let session = halted("MOV AX, 0FFFFh\nADD AX, 1\nHLT");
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
    let addition = halted("MOV AX, 7FFFh\nADD AX, 1\nHLT");
    assert_eq!(addition.registers().ax, 0x8000);
    assert!(addition.flags().overflow);
    assert!(addition.flags().sign);
    assert!(!addition.flags().carry);

    let subtraction = halted("MOV AX, 8000h\nSUB AX, 1\nHLT");
    assert_eq!(subtraction.registers().ax, 0x7FFF);
    assert!(subtraction.flags().overflow);
    assert!(!subtraction.flags().sign);
}

#[test]
fn subtraction_sets_borrow_sign_and_parity() {
    let session = halted("MOV AX, 0\nSUB AX, 1\nHLT");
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
    let adc = halted("MOV AX, 0FFFFh\nADD AX, 1\nMOV BX, 0\nADC BX, 0\nHLT");
    assert_eq!(adc.registers().bx, 1);
    assert!(!adc.flags().carry);

    let sbb = halted("MOV AX, 1\nSUB AX, 2\nMOV BX, 5\nSBB BX, 3\nHLT");
    assert_eq!(sbb.registers().bx, 1);
    assert!(!sbb.flags().carry);
}

#[test]
fn inc_and_dec_preserve_carry() {
    let increment = halted("MOV AX, 0FFFFh\nADD AX, 1\nINC AX\nHLT");
    assert_eq!(increment.registers().ax, 1);
    assert!(increment.flags().carry);

    let decrement = halted("MOV AX, 0\nSUB AX, 1\nDEC AX\nHLT");
    assert_eq!(decrement.registers().ax, 0xFFFE);
    assert!(decrement.flags().carry);
}

#[test]
fn cmp_only_updates_flags() {
    let session = halted("MOV AX, 5\nCMP AX, 7\nHLT");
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
    for (operation, expect_zero) in [
        ("AND AX, 0", true),
        ("OR AX, 0", false),
        ("XOR AX, AX", true),
    ] {
        let session = halted(&format!("MOV AX, 7FFFh\nADD AX, 1\n{operation}\nHLT"));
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
    let negative = halted("MOV AX, 1\nNEG AX\nHLT");
    assert_eq!(negative.registers().ax, 0xFFFF);
    assert!(negative.flags().carry);
    assert!(negative.flags().sign);

    let zero = halted("MOV AX, 0\nNEG AX\nHLT");
    assert_eq!(zero.registers().ax, 0);
    assert!(!zero.flags().carry);
    assert!(zero.flags().zero);
}

#[test]
fn byte_operations_use_byte_width_flags() {
    let session = halted("MOV AL, 7Fh\nADD AL, 1\nHLT");
    assert_eq!(session.registers().ax, 0x0080);
    assert!(session.flags().overflow);
    assert!(session.flags().sign);
    assert!(!session.flags().carry);
}

#[test]
fn data_is_little_endian_and_direct_memory_uses_ds() {
    let session = halted("value: DW 1234h\nMOV AX, [value]\nHLT");
    assert_eq!(session.registers().ax, 0x1234);
    assert_eq!(session.memory().read_byte(0, 0), 0x34);
    assert_eq!(session.memory().read_byte(0, 1), 0x12);
}

#[test]
fn reserved_data_is_zero_filled() {
    let session = halted("value: DB 1, ?, 2\nHLT");
    assert_eq!(session.memory().read_byte(0, 0), 1);
    assert_eq!(session.memory().read_byte(0, 1), 0);
    assert_eq!(session.memory().read_byte(0, 2), 2);
    assert_eq!(session.memory().read_byte(0, 3), 0);
}

#[test]
fn bp_relative_memory_defaults_to_ss() {
    let session = halted("MOV BP, 10h\nMOV WORD PTR [BP+2], 1234h\nMOV AX, [BP+2]\nHLT");
    assert_eq!(session.registers().ax, 0x1234);
    assert_eq!(session.memory().read_byte(0, 0x12), 0x34);
    assert_eq!(session.memory().read_byte(0, 0x13), 0x12);
}

#[test]
fn base_plus_index_addresses_work() {
    let session = halted("MOV BX, 10h\nMOV SI, 2\nMOV BYTE PTR [BX+SI], 7\nMOV AL, [BX+SI]\nHLT");
    assert_eq!(session.registers().ax, 7);
    assert_eq!(session.memory().read_byte(0, 0x12), 7);
}

#[test]
fn word_access_wraps_the_offset() {
    let session = halted("MOV WORD PTR [0FFFFh], 1234h\nHLT");
    assert_eq!(session.memory().read_physical_byte(0xFFFF), 0x34);
    assert_eq!(session.memory().read_physical_byte(0x0000), 0x12);
}

#[test]
fn physical_addresses_wrap_at_one_megabyte() {
    let session = halted("MOV AX, 0FFFFh\nMOV DS, AX\nMOV BYTE PTR [20h], 7\nHLT");
    assert_eq!(session.memory().read_physical_byte(0x10), 7);
    assert_eq!(session.memory().read_physical_byte(0x20), 0);
}

#[test]
fn direct_jump_skips_fall_through_code() {
    let session = halted("JMP target\nMOV AX, 1\ntarget: MOV AX, 2\nHLT");
    assert_eq!(session.registers().ax, 2);
}

#[test]
fn conditional_jump_conditions_are_exact() {
    fn takes(prefix: &str, jump: &str, taken: bool) {
        let source = format!("{prefix}\n{jump} target\nMOV BX, 1\nHLT\ntarget:\nMOV BX, 2\nHLT");
        let session = halted(&source);
        assert_eq!(
            session.registers().bx,
            if taken { 2 } else { 1 },
            "{jump} after {prefix}"
        );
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
    let zero = halted("MOV CX, 0\nJCXZ target\nMOV AX, 1\nHLT\ntarget: MOV AX, 2\nHLT");
    assert_eq!(zero.registers().ax, 2);

    let non_zero = halted("MOV CX, 1\nJCXZ target\nMOV AX, 1\nHLT\ntarget: MOV AX, 2\nHLT");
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
    let loope = halted("MOV CX, 3\nMOV AX, 0\nagain: INC AX\nCMP AX, AX\nLOOPE again\nHLT");
    assert_eq!(loope.registers().ax, 3);
    assert_eq!(loope.registers().cx, 0);

    let loopne = halted("MOV CX, 3\nMOV AX, 0\nagain: INC AX\nLOOPNE again\nHLT");
    assert_eq!(loopne.registers().ax, 3);
    assert_eq!(loopne.registers().cx, 0);

    let loopz = halted("MOV CX, 1\nMOV AX, 0\nagain: CMP AX, AX\nLOOPZ again\nHLT");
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
    assert_eq!(second.memory_changes[0].before, 0);
    assert_eq!(second.memory_changes[0].after, 0x34);
    assert_eq!(second.memory_changes[1].address, 0x21);
    assert_eq!(second.memory_changes[1].after, 0x12);

    assert_eq!(session.step().unwrap().instruction.mnemonic, Mnemonic::Hlt);
    assert_eq!(session.status(), ExecutionStatus::Halted);
    assert!(session.fault().is_none());
}

#[test]
fn unsupported_instructions_fault_explicitly() {
    let mut session = start("SHL AX, 1");
    assert_eq!(
        session.step(),
        Err(RuntimeFault::UnsupportedInstruction {
            mnemonic: Mnemonic::Shl,
            address: 0,
            location: Some(FaultLocation::new(1, 1, 9)),
        })
    );
    assert_eq!(session.status(), ExecutionStatus::Faulted);
    assert_eq!(
        session.fault(),
        Some(&RuntimeFault::UnsupportedInstruction {
            mnemonic: Mnemonic::Shl,
            address: 0,
            location: Some(FaultLocation::new(1, 1, 9)),
        })
    );
    // A faulted session remains safe and reports the same fault again.
    assert!(session.step().is_err());

    for source in ["PUSH AX", "POP BX", "CALL target\ntarget: RET", "INT 21h"] {
        let mut other = start(source);
        assert!(other.step().is_err(), "{source}");
        assert_eq!(other.status(), ExecutionStatus::Faulted, "{source}");
    }
}

#[test]
fn jumps_into_data_or_invalid_offsets_fault() {
    let mut data = start("JMP data\nMOV AX, 1\ndata: DB 0");
    assert_eq!(data.run(10), ExecutionStatus::Faulted);
    assert!(matches!(
        data.fault(),
        Some(RuntimeFault::InstructionPointerInData { .. })
    ));

    let mut invalid = start("JMP 100h");
    assert_eq!(invalid.run(10), ExecutionStatus::Faulted);
    assert_eq!(
        invalid.fault(),
        Some(&RuntimeFault::InvalidInstructionPointer {
            ip: 0x0100,
            location: None,
        })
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
    let addresses: Vec<u16> = session
        .history()
        .iter()
        .map(|record| record.address)
        .collect();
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
    let flags: Vec<&str> = record
        .flag_changes()
        .iter()
        .map(|change| change.flag)
        .collect();
    assert!(flags.contains(&"CF"));
    assert!(flags.contains(&"ZF"));
}

#[test]
fn runtime_faults_carry_source_locations() {
    let mut session = start("MOV AX, 1\nSHL AX, 1");
    let fault = session.step().and_then(|_| session.step()).unwrap_err();
    assert_eq!(fault.location(), Some(FaultLocation::new(2, 1, 9)));
    let mut again = start("MOV AX, 1\nSHL AX, 1");
    again.run(10);
    assert_eq!(
        again.fault().and_then(|fault| fault.location()),
        Some(FaultLocation::new(2, 1, 9))
    );
}

#[test]
fn writing_cs_is_rejected_even_if_a_program_is_constructed_manually() {
    let mut program = program("MOV AX, 1\nHLT");
    program.instructions[0].operands[0] = ResolvedOperand::Register(Register::Cs);
    let mut session = ExecutionSession::new(program);
    assert_eq!(
        session.step(),
        Err(RuntimeFault::InvalidRegisterWrite {
            register: Register::Cs,
            location: Some(FaultLocation::new(1, 1, 9)),
        })
    );
    assert_eq!(session.status(), ExecutionStatus::Faulted);
}

#[test]
fn malformed_constructed_addressing_faults_without_panicking() {
    let mut program = program("MOV AX, [BX]\nHLT");
    if let ResolvedOperand::Memory { base, .. } = &mut program.instructions[0].operands[1] {
        *base = Some(Register::Ax);
    } else {
        panic!("expected memory operand");
    }
    let mut session = ExecutionSession::new(program);
    assert!(matches!(
        session.step(),
        Err(RuntimeFault::InvalidOperand { .. })
    ));
    assert_eq!(session.status(), ExecutionStatus::Faulted);
}
