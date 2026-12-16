use assembly_engine::assemble;
use assembly_engine::cpu::{InputKind, StepOutcome};
use assembly_engine::execution::{ExecutionSession, ExecutionStatus};
use assembly_engine::instruction::{AssembledProgram, Mnemonic, Register, ResolvedOperand};
use assembly_engine::prefetch::PrefetchQueue;
use assembly_engine::{Cpu, CpuStatus};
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
    ExecutionSession::try_new(program(source)).expect("program encodes cleanly")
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
    assert_eq!(session.memory().read_byte(0, 3), 0xF4);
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
fn unsupported_interrupt_faults_explicitly() {
    let mut session = start("INT 10h");
    let fault = session.step().unwrap_err();
    assert_eq!(fault.kind(), "unsupported-interrupt");
    assert_eq!(fault.location().unwrap().line, 1);
    assert!(session.step().is_err());
}

#[test]
fn jumping_into_memory_bytes_executes_decoded_instructions_and_invalid_opcodes_fault() {
    let mut executable_data = start("JMP data\nMOV AX, 1\ndata: DB 0B8h, 34h, 12h, 0F4h");
    assert_eq!(executable_data.run(10), ExecutionStatus::Halted);
    assert_eq!(executable_data.registers().ax, 0x1234);

    let mut invalid_opcode = start("JMP data\nMOV AX, 1\ndata: DB 60h");
    assert_eq!(invalid_opcode.run(10), ExecutionStatus::Faulted);
    assert_eq!(
        invalid_opcode.fault().map(RuntimeFault::kind),
        Some("invalid-instruction")
    );

    // Zero-filled memory at 0100h decodes as ADD [BX+SI], AL on 8086.
    let mut zeroes = start("JMP 100h");
    assert_eq!(zeroes.run(2), ExecutionStatus::Paused);
    assert_eq!(zeroes.ip(), 0x0102);
}

#[test]
fn data_before_between_and_after_instructions_executes_correctly() {
    let source = concat!(
        "first: DB 11h\n",
        "MOV AL, [first]\n",
        "JMP resume\n",
        "middle: DB 22h\n",
        "resume: ADD AL, [middle]\n",
        "ADD AL, [last]\n",
        "HLT\n",
        "last: DB 33h",
    );
    let session = halted(source);
    assert_eq!(session.registers().ax, 0x0066);
    assert_eq!(session.memory().read_byte(0, 0), 0x11);
    assert_eq!(session.memory().read_byte(0, 8), 0x22);
    assert_eq!(session.memory().read_byte(0, 18), 0x33);
}

#[test]
fn odd_address_six_byte_instruction_uses_prefetch_queue_without_starvation() {
    let mut session = start("NOP\nMOV WORD PTR [0FFFFh], 1234h\nHLT");
    let first = session.step().unwrap();
    assert_eq!(first.instruction.mnemonic, Mnemonic::Nop);
    assert_eq!(first.bytes, vec![0x90]);
    assert_eq!(session.ip(), 1);
    assert_eq!(session.cpu().pipeline.queue.empty_wait_count, 0);

    let second = session.step().unwrap();
    assert_eq!(second.ip_before, 1);
    assert_eq!(second.bytes, vec![0xC7, 0x06, 0xFF, 0xFF, 0x34, 0x12]);
    assert_eq!(session.memory().read_physical_byte(0xFFFF), 0x34);
    assert_eq!(session.memory().read_physical_byte(0x0000), 0x12);
    assert_eq!(session.cpu().pipeline.queue.empty_wait_count, 0);
    assert_eq!(session.cpu().pipeline.queue.consumed_bytes, 7);
    assert!(session.cpu().pipeline.queue.entries.len() <= 6);

    let third = session.step().unwrap();
    assert_eq!(third.instruction.mnemonic, Mnemonic::Hlt);
    assert_eq!(session.status(), ExecutionStatus::Halted);
    assert_eq!(session.cpu().pipeline.queue.empty_wait_count, 0);
    assert_eq!(session.cpu().pipeline.queue.consumed_bytes, 8);
    assert!(session.cpu().pipeline.queue.fetched_bytes >= 8);
}

#[test]
fn queue_starvation_only_occurs_on_direct_empty_consume() {
    let session = start("NOP\nHLT");
    let mut queue = PrefetchQueue::new(0, 0);
    assert!(queue.consume().is_none());
    assert_eq!(queue.empty_wait_count, 1);
    assert!(queue.fetch(session.memory()));
    assert_eq!(queue.consume().unwrap().byte, 0x90);
    assert_eq!(queue.empty_wait_count, 1);
}

#[test]
fn branches_preserve_or_flush_the_prefetch_queue() {
    let mut not_taken = start("CMP AX, 0\nJNE target\nMOV BX, 5\nHLT\ntarget: MOV BX, 9\nHLT");
    not_taken.step().unwrap();
    not_taken.step().unwrap();
    assert_eq!(not_taken.cpu().pipeline.queue.flush_count, 0);
    assert!(not_taken.cpu().pipeline.queue.last_flush.is_none());
    assert!(!not_taken.cpu().pipeline.queue.entries.is_empty());
    assert_eq!(not_taken.cpu().pipeline.queue.empty_wait_count, 0);
    assert_eq!(not_taken.run(10), ExecutionStatus::Halted);
    assert_eq!(not_taken.registers().bx, 5);

    let mut taken = start("CMP AX, 0\nJE target\nMOV BX, 5\nHLT\ntarget: MOV BX, 9\nHLT");
    taken.step().unwrap();
    taken.step().unwrap();
    assert_eq!(taken.cpu().pipeline.queue.flush_count, 1);
    let flush = taken.cpu().pipeline.queue.last_flush.as_ref().unwrap();
    assert_eq!(flush.target, 10);
    assert!(flush.discarded > 0);
    assert!(taken.cpu().pipeline.queue.entries.is_empty());
    assert_eq!(taken.cpu().pipeline.queue.empty_wait_count, 0);
    assert_eq!(taken.run(10), ExecutionStatus::Halted);
    assert_eq!(taken.registers().bx, 9);
}

#[test]
fn jumps_into_interior_instruction_byte_decode_from_memory() {
    // `JMP 4` (E9 01 00) at 0..3; `MOV AX, 90F4h` (B8 F4 90) at 3..6.
    // Offset 4 holds F4h (HLT) inside the MOV immediate operand.
    let mut session = start("JMP 4\nMOV AX, 90F4h");
    let jmp = session.step().unwrap();
    assert_eq!(jmp.ip_after, 4);
    let hlt = session.step().unwrap();
    assert_eq!(hlt.instruction.mnemonic, Mnemonic::Hlt);
    assert_eq!(hlt.instruction.span.line, 0);
    assert_eq!(hlt.instruction.text, "HLT");
    assert_eq!(hlt.bytes, vec![0xF4]);
    assert_eq!(session.status(), ExecutionStatus::Halted);
    assert_eq!(session.registers().ax, 0);
    assert_eq!(session.cpu().pipeline.queue.empty_wait_count, 0);

    assert!(session.step_back());
    assert_eq!(session.ip(), 4);
    assert!(session.step_back());
    assert_eq!(session.ip(), 0);
    assert_eq!(session.cpu().pipeline.stage, "ready");
}

#[test]
fn step_back_restores_exact_pipeline_state() {
    let mut session = start("CMP AX, 0\nJE target\nNOP\ntarget: MOV BX, 7\nHLT");
    let mut snapshots = Vec::new();
    while session.status() != ExecutionStatus::Halted {
        snapshots.push(session.cpu().pipeline.clone());
        session.step().unwrap();
    }
    for expected in snapshots.into_iter().rev() {
        assert!(session.step_back());
        assert_eq!(session.cpu().pipeline, expected);
    }
    assert!(!session.step_back());
}

#[test]
fn dos_int21_char_input_with_and_without_echo() {
    let mut session = start("MOV AH, 01h\nINT 21h\nMOV BL, AL\nMOV AH, 08h\nINT 21h\nHLT");
    assert_eq!(session.run(10), ExecutionStatus::WaitingForInput);
    assert_eq!(session.ip(), 2);
    assert_eq!(session.step_count(), 1);
    assert_eq!(session.history_len(), 1);
    assert_eq!(session.cpu().pipeline.stage, "waiting-for-input");
    assert_eq!(
        session.pending_input().map(|request| request.kind),
        Some(InputKind::CharWithEcho)
    );
    assert!(session.submit_input(b"").is_err());
    assert_eq!(session.status(), ExecutionStatus::WaitingForInput);

    let first_input = session.submit_input(b"A").unwrap();
    assert_eq!(first_input.ip_before, 2);
    assert_eq!(first_input.ip_after, 4);
    assert_eq!(session.registers().read(Register::Al), u16::from(b'A'));
    assert_eq!(session.cpu().output, "A");
    assert_eq!(session.step_count(), 2);

    assert_eq!(session.run(10), ExecutionStatus::WaitingForInput);
    assert_eq!(
        session.pending_input().map(|request| request.kind),
        Some(InputKind::CharWithoutEcho)
    );
    session.submit_input(b"Z").unwrap();
    assert_eq!(session.registers().read(Register::Al), u16::from(b'Z'));
    assert_eq!(session.registers().read(Register::Bl), u16::from(b'A'));
    assert_eq!(session.cpu().output, "A");
    assert_eq!(session.run(10), ExecutionStatus::Halted);
}

#[test]
fn dos_int21_buffered_input_and_step_back() {
    let source = "buf: DB 4, 2, 'H', 'I', 0, 0\nMOV DX, OFFSET buf\nMOV AH, 0Ah\nINT 21h\nHLT";
    let mut session = start(source);
    let before_wait = {
        assert!(matches!(
            session.step_outcome().unwrap(),
            StepOutcome::Completed(_)
        ));
        assert!(matches!(
            session.step_outcome().unwrap(),
            StepOutcome::Completed(_)
        ));
        session.cpu().pipeline.clone()
    };
    match session.step_outcome().unwrap() {
        StepOutcome::WaitingForInput(request) => {
            assert_eq!(request.kind, InputKind::BufferedLine);
            assert_eq!(request.max_length, 3);
            assert_eq!(request.initial_bytes, vec![b'H', b'I']);
        }
        other => panic!("expected WaitingForInput, got {other:?}"),
    }
    assert_eq!(session.status(), ExecutionStatus::WaitingForInput);
    assert_eq!(session.step_count(), 2);

    let record = session.submit_input(b"HELLO\r\n").unwrap();
    assert_eq!(session.memory().read_byte(0, 0), 4);
    assert_eq!(session.memory().read_byte(0, 1), 3);
    assert_eq!(session.memory().read_byte(0, 2), b'H');
    assert_eq!(session.memory().read_byte(0, 3), b'E');
    assert_eq!(session.memory().read_byte(0, 4), b'L');
    assert_eq!(session.memory().read_byte(0, 5), 0x0D);
    assert_eq!(session.cpu().output, "HEL\r");
    assert!(!record.memory_changes.is_empty());

    assert!(session.step_back());
    assert_eq!(session.memory().read_byte(0, 1), 2);
    assert_eq!(session.memory().read_byte(0, 2), b'H');
    assert_eq!(session.memory().read_byte(0, 3), b'I');
    assert_eq!(session.memory().read_byte(0, 5), 0);
    assert_eq!(session.cpu().output, "");
    assert_eq!(session.cpu().pipeline, before_wait);
    assert_eq!(session.status(), ExecutionStatus::Paused);

    // Invalid multi-byte character input must leave the pending request and CPU
    // state intact so a subsequent valid single-byte submission succeeds.
    let mut char_session = start("MOV AH, 01h\nINT 21h\nHLT");
    assert_eq!(char_session.run(10), ExecutionStatus::WaitingForInput);
    let ip_before_invalid = char_session.ip();
    let registers_before_invalid = *char_session.registers();
    let steps_before_invalid = char_session.step_count();
    assert!(char_session.submit_input(b"AB").is_err());
    assert_eq!(char_session.status(), ExecutionStatus::WaitingForInput);
    assert!(char_session.pending_input().is_some());
    assert_eq!(char_session.ip(), ip_before_invalid);
    assert_eq!(*char_session.registers(), registers_before_invalid);
    assert_eq!(char_session.step_count(), steps_before_invalid);
    char_session.submit_input(b"A").unwrap();
    assert_eq!(char_session.registers().read(Register::Al), u16::from(b'A'));
    assert_eq!(char_session.cpu().output, "A");
}

#[test]
fn dos_int21_buffered_input_zero_max_len_completes_immediately() {
    let mut session = start("buf: DB 0, 9\nMOV DX, OFFSET buf\nMOV AH, 0Ah\nINT 21h\nHLT");
    assert_eq!(session.run(10), ExecutionStatus::Halted);
    assert_eq!(session.memory().read_byte(0, 1), 9);
}

#[test]
fn step_back_cancels_pending_input_without_popping_prior_step() {
    let mut session = start("MOV AH, 01h\nINT 21h\nHLT");
    session.step().unwrap();
    let pipeline_before = session.cpu().pipeline.clone();
    assert!(matches!(
        session.step_outcome().unwrap(),
        StepOutcome::WaitingForInput(_)
    ));
    assert!(session.step_back());
    assert_eq!(session.status(), ExecutionStatus::Paused);
    assert!(session.pending_input().is_none());
    assert_eq!(session.history_len(), 1);
    assert_eq!(session.step_count(), 1);
    assert_eq!(session.ip(), 2);
    assert_eq!(session.cpu().pipeline, pipeline_before);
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
    let mut session = ExecutionSession::try_with_history_limit(program, 4).unwrap();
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
    let mut session = start("MOV AX, 1\nDIV BL");
    let fault = session.step().and_then(|_| session.step()).unwrap_err();
    assert_eq!(fault.location(), Some(FaultLocation::new(2, 1, 6)));
    let mut again = start("MOV AX, 1\nDIV BL");
    again.run(10);
    assert_eq!(
        again.fault().and_then(|fault| fault.location()),
        Some(FaultLocation::new(2, 1, 6))
    );
}

#[test]
fn unencodable_constructed_ir_is_rejected_at_initialization() {
    let mut cs_write = program("MOV AX, 1\nHLT");
    cs_write.instructions[0].operands[0] = ResolvedOperand::Register(Register::Cs);
    let cpu_err = match Cpu::try_new(cs_write.clone()) {
        Ok(_) => panic!("expected Cpu::try_new to reject CS write"),
        Err(err) => err,
    };
    assert_eq!(cpu_err.address, 0);
    assert_eq!(cpu_err.span.line, 1);
    assert!(ExecutionSession::try_new(cs_write).is_err());

    let mut bad_addr = program("MOV AX, [BX]\nHLT");
    if let ResolvedOperand::Memory { base, .. } = &mut bad_addr.instructions[0].operands[1] {
        *base = Some(Register::Ax);
    } else {
        panic!("expected memory operand");
    }
    let addr_err = ExecutionSession::try_new(bad_addr).unwrap_err();
    assert_eq!(addr_err.address, 0);
    assert_eq!(addr_err.span.line, 1);
}

#[test]
fn execution_reads_modified_immediate_byte_from_memory() {
    let mut cpu = Cpu::try_new(program("MOV AX, 0001h\nHLT")).unwrap();
    assert_eq!(cpu.memory.read_byte(0, 0), 0xB8);
    assert_eq!(cpu.memory.read_byte(0, 1), 0x01);
    assert_eq!(cpu.memory.read_byte(0, 2), 0x00);
    assert_eq!(cpu.memory.read_byte(0, 3), 0xF4);

    // Mutate the executable immediate byte directly in emulated memory.
    cpu.memory.write_byte(0, 1, 0x42);
    let record = cpu.step().unwrap();
    assert_eq!(cpu.registers.ax, 0x0042);
    assert_eq!(record.bytes, vec![0xB8, 0x42, 0x00]);
    assert_eq!(record.instruction.span.line, 0);
    assert_eq!(record.instruction.text, "MOV");

    let halt = cpu.step().unwrap();
    assert_eq!(halt.instruction.mnemonic, Mnemonic::Hlt);
    assert_eq!(halt.instruction.span.line, 2);
    assert_eq!(cpu.status, CpuStatus::Halted);
}

#[test]
fn modifying_opcode_in_memory_changes_execution_or_faults_without_ir_fallback() {
    // Changing opcode B8h (MOV AX, imm16) to BBh (MOV BX, imm16) must decode
    // and execute MOV BX, 0001h without reusing MOV AX's source mapping.
    let mut retargeted = Cpu::try_new(program("MOV AX, 0001h\nHLT")).unwrap();
    retargeted.memory.write_byte(0, 0, 0xBB);
    let record = retargeted.step().unwrap();
    assert_eq!(retargeted.registers.ax, 0);
    assert_eq!(retargeted.registers.bx, 0x0001);
    assert_eq!(record.instruction.span.line, 0);
    assert_eq!(record.instruction.text, "MOV");

    // Replacing opcode B8h with invalid opcode 60h must fault cleanly with no
    // IR fallback and no misleading source location from MOV AX, 0001h.
    let mut invalid = Cpu::try_new(program("MOV AX, 0001h\nHLT")).unwrap();
    invalid.memory.write_byte(0, 0, 0x60);
    let fault = invalid.step().unwrap_err();
    assert_eq!(fault.kind(), "invalid-instruction");
    assert_eq!(fault.location(), None);
    assert!(fault.message().contains("0000:0000"), "{}", fault.message());
    assert!(fault.message().contains("60"), "{}", fault.message());
    assert_eq!(invalid.status, CpuStatus::Faulted);
    assert_eq!(invalid.registers.ax, 0);
}

#[test]
fn apply_program_updates_byte_accurate_source_mapping() {
    let initial = assemble("ADD AX, 1\nHLT");
    let mut session =
        ExecutionSession::try_with_symbols(initial.program.unwrap(), initial.symbols).unwrap();
    let updated = assemble("SUB AX, 1\nHLT");
    session
        .apply_program(updated.program.unwrap(), updated.symbols)
        .unwrap();
    let record = session.step().unwrap();
    assert_eq!(session.registers().ax, 0xFFFF);
    assert_eq!(record.bytes, vec![0x81, 0xE8, 0x01, 0x00]);
    assert_eq!(record.instruction.text, "SUB");
    assert_eq!(record.instruction.span.line, 1);

    // Mutate the original instruction in memory and verify stale mapping
    // is not attached to the modified bytes.
    let mut cpu = Cpu::try_new(program("MOV AX, 1\nHLT")).unwrap();
    cpu.memory.write_byte(0, 1, 0x99);
    let modified = cpu.step().unwrap();
    assert_eq!(cpu.registers.ax, 0x0099);
    assert_eq!(modified.instruction.span.line, 0);
    assert_eq!(modified.instruction.span.length, 0);
}

#[test]
fn consolidated_8086_instruction_families_execute_from_encoded_memory() {
    // Data transfer + arithmetic/logical.
    let alu = halted(concat!(
        "slot: DW 0\n",
        "MOV AX, 10h\n",
        "MOV BX, 3\n",
        "MOV [slot], AX\n",
        "MOV CX, [slot]\n",
        "ADD CX, BX\n",
        "SUB CX, 1\n",
        "CMP CX, 12h\n",
        "ADC CX, 1\n",
        "SBB CX, 1\n",
        "AND CX, 0FFh\n",
        "OR CX, 20h\n",
        "XOR CX, 0Fh\n",
        "HLT",
    ));
    assert_eq!(alu.memory().read_word(0, 0), 0x0010);
    assert_eq!(alu.registers().cx, (0x12 | 0x20) ^ 0x0F);

    // Unary + multiply/divide.
    let unary = halted(concat!(
        "MOV AL, 4\n",
        "INC AL\n",
        "DEC AL\n",
        "NOT AL\n",
        "NEG AL\n",
        "MOV BL, 3\n",
        "MUL BL\n",
        "MOV BL, 5\n",
        "DIV BL\n",
        "MOV BX, -2\n",
        "MOV AX, 6\n",
        "IMUL BX\n",
        "MOV BX, 3\n",
        "IDIV BX\n",
        "HLT",
    ));
    assert_eq!(unary.registers().ax as i16, -4);
    assert_eq!(unary.registers().dx, 0);

    // Shifts and rotates.
    let shifts = halted(concat!(
        "MOV AL, 81h\n",
        "SHL AL, 1\n",
        "SHR AL, 1\n",
        "MOV CL, 1\n",
        "ROL AL, CL\n",
        "ROR AL, CL\n",
        "RCL AL, 1\n",
        "RCR AL, 1\n",
        "MOV AL, 80h\n",
        "SAR AL, 1\n",
        "HLT",
    ));
    assert_eq!(shifts.registers().ax, 0x00C0);

    // Control transfer + stack + system (JMP, CALL, RET, conditional, LOOP,
    // PUSH, POP, INT 21h, NOP, HLT).
    let control = halted(concat!(
        "MOV CX, 3\n",
        "MOV AX, 0\n",
        "again: NOP\n",
        "PUSH AX\n",
        "CALL add_two\n",
        "POP BX\n",
        "LOOP again\n",
        "CMP AX, 6\n",
        "JNE wrong\n",
        "JE emit\n",
        "add_two: ADD AX, 2\n",
        "RET\n",
        "wrong: MOV AX, 0DEADh\n",
        "HLT\n",
        "emit: MOV DL, 4Bh\n",
        "MOV AH, 02h\n",
        "INT 21h\n",
        "JMP finish\n",
        "MOV AX, 0BEEFh\n",
        "finish: HLT",
    ));
    assert_eq!(control.registers().ax, 0x0206);
    assert_eq!(control.registers().bx, 4);
    assert_eq!(control.registers().cx, 0);
    assert_eq!(control.cpu().output, "K");
    assert_eq!(control.memory().read_byte(0, 0), 0xB9);
}

#[test]
fn software_interrupt_ivt_dispatch_iret_and_step_back() {
    let source = concat!(
        "JMP start\n",
        "pad: DB 0\n",
        "vector1: DW handler, 0\n",
        "start:\n",
        "STI\n",
        "STD\n",
        "MOV BX, 0\n",
        "INT 1\n",
        "HLT\n",
        "handler:\n",
        "CLI\n",
        "CLD\n",
        "IRET",
    );
    let mut session = start(source);
    assert_eq!(session.memory().read_word(0, 4), 16);
    assert_eq!(session.memory().read_word(0, 6), 0);

    // Execute JMP start, STI, STD, MOV BX, 0.
    session.step().unwrap();
    assert_eq!(session.ip(), 8);
    session.step().unwrap();
    assert!(session.flags().interrupt);
    session.step().unwrap();
    assert!(session.flags().direction);
    session.step().unwrap();
    assert_eq!(session.registers().bx, 0);

    let sp_before = session.registers().sp;
    let cs_before = session.registers().cs;
    let ip_before = session.ip();
    let flags_before = *session.flags();
    let pipeline_before = session.cpu().pipeline.clone();
    let stack_before = [
        session.memory().read_word(0, sp_before.wrapping_sub(6)),
        session.memory().read_word(0, sp_before.wrapping_sub(4)),
        session.memory().read_word(0, sp_before.wrapping_sub(2)),
    ];

    // INT 1 dispatches through IVT[1] at 00004h and clears IF/TF.
    session.step().unwrap();
    assert_eq!(session.ip(), 16);
    assert_eq!(session.registers().cs, 0);
    assert_eq!(session.registers().sp, sp_before.wrapping_sub(6));
    assert!(!session.flags().interrupt);
    assert!(!session.flags().trap);
    assert!(session.flags().direction);
    assert_eq!(
        session.memory().read_word(0, session.registers().sp),
        ip_before.wrapping_add(2)
    );
    assert_eq!(
        session
            .memory()
            .read_word(0, session.registers().sp.wrapping_add(2)),
        cs_before
    );
    assert_eq!(
        session
            .memory()
            .read_word(0, session.registers().sp.wrapping_add(4)),
        flags_before.to_word()
    );
    assert_eq!(session.cpu().pipeline.queue.flush_count, 2);

    // Step Back restores registers, flags, stack memory, and pipeline state.
    assert!(session.step_back());
    assert_eq!(session.ip(), ip_before);
    assert_eq!(session.registers().cs, cs_before);
    assert_eq!(session.registers().sp, sp_before);
    assert_eq!(*session.flags(), flags_before);
    assert_eq!(session.cpu().pipeline, pipeline_before);
    assert_eq!(
        [
            session.memory().read_word(0, sp_before.wrapping_sub(6)),
            session.memory().read_word(0, sp_before.wrapping_sub(4)),
            session.memory().read_word(0, sp_before.wrapping_sub(2)),
        ],
        stack_before
    );

    // Re-run INT 1, CLI, CLD, and IRET; confirm full flag and SP restoration.
    session.step().unwrap();
    session.step().unwrap();
    assert!(!session.flags().interrupt);
    session.step().unwrap();
    assert!(!session.flags().direction);
    session.step().unwrap();
    assert_eq!(session.ip(), ip_before.wrapping_add(2));
    assert_eq!(session.registers().cs, cs_before);
    assert_eq!(session.registers().sp, sp_before);
    assert_eq!(*session.flags(), flags_before);
    assert_eq!(session.step().unwrap().instruction.mnemonic, Mnemonic::Hlt);
    assert_eq!(session.status(), ExecutionStatus::Halted);

    // Also verify TF and all status flags are cleared/restored across INT/IRET.
    let tf_source = concat!(
        "JMP start\n",
        "pad: DB 0\n",
        "vector1: DW handler, 0\n",
        "start:\n",
        "MOV AX, 0FD7h\n",
        "PUSH AX\n",
        "POPF\n",
        "INT 1\n",
        "HLT\n",
        "handler:\n",
        "CLI\n",
        "CLD\n",
        "IRET",
    );
    let mut tf_session = start(tf_source);
    tf_session.step().unwrap(); // JMP start
    tf_session.step().unwrap(); // MOV AX, 0FD7h
    tf_session.step().unwrap(); // PUSH AX
    tf_session.step().unwrap(); // POPF
    let saved_flags = *tf_session.flags();
    assert_eq!(saved_flags.to_word(), 0x0FD7);
    assert!(saved_flags.trap);
    assert!(saved_flags.interrupt);
    assert!(saved_flags.direction);
    let tf_sp = tf_session.registers().sp;
    tf_session.step().unwrap(); // INT 1
    assert!(!tf_session.flags().interrupt);
    assert!(!tf_session.flags().trap);
    assert!(tf_session.flags().direction);
    tf_session.step().unwrap(); // CLI
    tf_session.step().unwrap(); // CLD
    tf_session.step().unwrap(); // IRET
    assert_eq!(*tf_session.flags(), saved_flags);
    assert_eq!(tf_session.registers().sp, tf_sp);
    assert_eq!(tf_session.status(), ExecutionStatus::Running);

    // Uninstalled vector faults without corrupting SP, IP, CS, flags, or stack.
    let mut uninstalled = start("STI\nINT 2\nHLT");
    uninstalled.step().unwrap();
    let fault_sp = uninstalled.registers().sp;
    let fault_cs = uninstalled.registers().cs;
    let fault_ip = uninstalled.ip();
    let fault_flags = *uninstalled.flags();
    let fault_stack = [
        uninstalled.memory().read_word(0, fault_sp.wrapping_sub(6)),
        uninstalled.memory().read_word(0, fault_sp.wrapping_sub(4)),
        uninstalled.memory().read_word(0, fault_sp.wrapping_sub(2)),
    ];
    let err = uninstalled.step().unwrap_err();
    assert!(err.message().contains("unsupported interrupt 02h"));
    assert_eq!(uninstalled.registers().sp, fault_sp);
    assert_eq!(uninstalled.registers().cs, fault_cs);
    assert_eq!(uninstalled.ip(), fault_ip);
    assert_eq!(*uninstalled.flags(), fault_flags);
    assert_eq!(
        [
            uninstalled.memory().read_word(0, fault_sp.wrapping_sub(6)),
            uninstalled.memory().read_word(0, fault_sp.wrapping_sub(4)),
            uninstalled.memory().read_word(0, fault_sp.wrapping_sub(2)),
        ],
        fault_stack
    );
}
