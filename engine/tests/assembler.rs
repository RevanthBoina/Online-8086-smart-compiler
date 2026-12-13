mod support;

use assembly_engine::assembler::assemble;
use assembly_engine::diagnostics::codes;
use assembly_engine::instruction::{
    DataDirective, Mnemonic, Register, ResolvedDataValue, ResolvedOperand, Size, SymbolKind,
};
use support::program;

fn assert_has_code(source: &str, code: &'static str) {
    let result = assemble(source);
    assert!(
        !result.succeeded(),
        "source unexpectedly assembled: {source}"
    );
    assert!(
        result.diagnostics.iter().any(|d| d.code == code),
        "expected {code}, got {:#?}",
        result.diagnostics
    );
}

#[test]
fn mov_register_to_register() {
    let assembled = program("MOV AX, BX");
    let instruction = &assembled.instructions[0];
    assert_eq!(instruction.mnemonic, Mnemonic::Mov);
    assert_eq!(instruction.size, 2);
    assert_eq!(
        instruction.operands[0],
        ResolvedOperand::Register(Register::Ax)
    );
    assert_eq!(
        instruction.operands[1],
        ResolvedOperand::Register(Register::Bx)
    );
}

#[test]
fn mov_immediate_to_register() {
    let assembled = program("MOV AX, 1234h\nMOV BL, -1");
    assert_eq!(assembled.instructions[0].size, 3);
    assert_eq!(
        assembled.instructions[0].operands[1],
        ResolvedOperand::Immediate {
            value: 0x1234,
            size: Size::Word,
            offset_of: false
        }
    );
    assert_eq!(assembled.instructions[1].size, 2);
    assert_eq!(
        assembled.instructions[1].operands[1],
        ResolvedOperand::Immediate {
            value: -1,
            size: Size::Byte,
            offset_of: false
        }
    );
}

#[test]
fn byte_and_word_memory_operands() {
    let assembled =
        program("MOV BYTE PTR [BX+SI], 5\nMOV WORD PTR [BP], AX\nMOV AL, [DI]\nMOV [1234h], AX");
    let first = &assembled.instructions[0];
    assert_eq!(first.size, 3);
    let ResolvedOperand::Memory {
        size,
        base,
        index,
        displacement,
        direct_address,
        ..
    } = &first.operands[0]
    else {
        panic!("expected memory");
    };
    assert_eq!(*size, Size::Byte);
    assert_eq!(*base, Some(Register::Bx));
    assert_eq!(*index, Some(Register::Si));
    assert_eq!(*displacement, 0);
    assert_eq!(
        first.operands[1],
        ResolvedOperand::Immediate {
            value: 5,
            size: Size::Byte,
            offset_of: false
        }
    );
    assert_eq!(*direct_address, None);

    let second = &assembled.instructions[1];
    assert_eq!(second.size, 3);
    let ResolvedOperand::Memory {
        size,
        base,
        displacement,
        ..
    } = &second.operands[0]
    else {
        panic!("expected memory");
    };
    assert_eq!(*size, Size::Word);
    assert_eq!(*base, Some(Register::Bp));
    assert_eq!(*displacement, 0);

    let third = &assembled.instructions[2];
    assert_eq!(third.size, 2);
    assert_eq!(third.operands[0].size(), Size::Byte);

    let fourth = &assembled.instructions[3];
    let ResolvedOperand::Memory {
        direct_address,
        size,
        ..
    } = &fourth.operands[0]
    else {
        panic!("expected memory");
    };
    assert_eq!(*direct_address, Some(0x1234));
    assert_eq!(*size, Size::Word);
}

#[test]
fn db_and_dw_declarations() {
    let assembled = program("A: DB 10\nB: DW 1000\nC: DB ?\nD: DW -2");
    let result = assemble("A: DB 10\nB: DW 1000\nC: DB ?\nD: DW -2");
    let symbols = result.symbols;
    assert_eq!(symbols[0].address, 0);
    assert_eq!(symbols[0].kind, SymbolKind::Data);
    assert_eq!(symbols[0].size, 1);
    assert_eq!(symbols[1].address, 1);
    assert_eq!(symbols[1].size, 2);
    assert_eq!(symbols[2].address, 3);
    assert_eq!(symbols[3].address, 4);
    assert_eq!(symbols[3].size, 2);
    assert_eq!(assembled.data.len(), 4);
    assert_eq!(assembled.data[0].values, vec![ResolvedDataValue::Byte(10)]);
    assert_eq!(
        assembled.data[1].values,
        vec![ResolvedDataValue::Word(1000)]
    );
    assert_eq!(
        assembled.data[2].values,
        vec![ResolvedDataValue::Uninitialized(1)]
    );
    assert_eq!(
        assembled.data[3].values,
        vec![ResolvedDataValue::Word(0xFFFE)]
    );
}

#[test]
fn multiple_data_values_and_strings() {
    let assembled = program("msg: DB 'Hi', 0, '!'\nvals: DW 1, 2, 3\nempty: DB ?");
    assert_eq!(assembled.data[0].directive, DataDirective::Db);
    assert_eq!(assembled.data[0].size, 4);
    assert_eq!(
        assembled.data[0].values,
        vec![
            ResolvedDataValue::Bytes(vec![b'H', b'i']),
            ResolvedDataValue::Byte(0),
            ResolvedDataValue::Bytes(vec![b'!']),
        ]
    );
    assert_eq!(assembled.data[1].size, 6);
    assert_eq!(assembled.data[1].values.len(), 3);
    assert_eq!(
        assembled.data[2].values,
        vec![ResolvedDataValue::Uninitialized(1)]
    );
}

#[test]
fn offset_expressions() {
    let result = assemble("A1: DB 10\nA2: DB 20\nMOV SI, OFFSET A1\nMOV BX, OFFSET A2");
    assert!(result.succeeded(), "{:#?}", result.diagnostics);
    let assembled = result.program.unwrap();
    assert_eq!(
        assembled.instructions[0].operands[1],
        ResolvedOperand::Immediate {
            value: 0,
            size: Size::Word,
            offset_of: true
        }
    );
    assert_eq!(
        assembled.instructions[1].operands[1],
        ResolvedOperand::Immediate {
            value: 1,
            size: Size::Word,
            offset_of: true
        }
    );
}

#[test]
fn forward_and_backward_label_references() {
    let assembled = program("JMP later\nback:\nNOP\nlater:\nJMP back\nCALL later");
    assert_eq!(assembled.instructions.len(), 4);
    assert_eq!(assembled.instructions[0].size, 3);
    assert_eq!(assembled.instructions[1].address, 3);
    assert_eq!(assembled.instructions[2].address, 4);
    assert_eq!(assembled.instructions[2].size, 3);
    assert_eq!(assembled.instructions[3].size, 3);
    assert_eq!(assembled.instructions[3].address, 7);
}

#[test]
fn decimal_hexadecimal_and_binary_literals() {
    let assembled = program("MOV AX, 100\nMOV BX, 1234h\nMOV CX, 0x10\nMOV DX, 1010b");
    let values: Vec<i64> = assembled
        .instructions
        .iter()
        .map(|instruction| match instruction.operands[1] {
            ResolvedOperand::Immediate { value, .. } => value,
            _ => panic!("expected immediate"),
        })
        .collect();
    assert_eq!(values, vec![100, 0x1234, 16, 10]);
}

#[test]
fn invalid_instructions_and_operand_counts() {
    assert_has_code("FROB AX", codes::UNKNOWN_INSTRUCTION);
    assert_has_code("XCHG AX, BX", codes::UNSUPPORTED_INSTRUCTION);
    assert_has_code("MOV AX", codes::OPERAND_COUNT);
    assert_has_code("MOV AX, BX, CX", codes::OPERAND_COUNT);
    assert_has_code("HLT AX", codes::OPERAND_COUNT);
    assert_has_code("NOP AX", codes::OPERAND_COUNT);
}

#[test]
fn invalid_register_width_combinations() {
    assert_has_code("MOV AL, AX", codes::OPERAND_SIZE);
    assert_has_code("ADD AX, BL", codes::OPERAND_SIZE);
    assert_has_code("MOV AX, BL", codes::OPERAND_SIZE);
    assert_has_code("MOV DS, AL", codes::OPERAND_SIZE);
    assert_has_code("MOV AL, DS", codes::OPERAND_SIZE);
    assert_has_code("PUSH AL", codes::OPERAND_SIZE);
}

#[test]
fn invalid_memory_addressing() {
    assert_has_code("MOV AX, [AX]", codes::INVALID_ADDRESSING);
    assert_has_code("MOV AX, [SP]", codes::INVALID_ADDRESSING);
    assert_has_code("MOV AX, [BX+BP]", codes::INVALID_ADDRESSING);
    assert_has_code("MOV AX, [SI+DI]", codes::INVALID_ADDRESSING);
    assert_has_code("MOV [BX], 1", codes::AMBIGUOUS_SIZE);
    assert_has_code("MOV WORD PTR [BX], AL", codes::OPERAND_SIZE);
    assert_has_code("MOV AX, BYTE PTR [BX]", codes::OPERAND_SIZE);
    assert_has_code("MOV AX, [", codes::EXPECTED_BRACKET);
}

#[test]
fn undefined_labels_and_duplicate_symbols() {
    assert_has_code("MOV AX, OFFSET missing", codes::UNDEFINED_SYMBOL);
    assert_has_code("JMP nowhere", codes::UNDEFINED_SYMBOL);
    let duplicate = assemble("start: NOP\nstart: HLT");
    assert!(!duplicate.succeeded());
    assert!(duplicate
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == codes::DUPLICATE_SYMBOL));
    assert_eq!(duplicate.symbols.len(), 1);
}

#[test]
fn empty_and_comment_only_sources() {
    for source in ["", "\n\n", "; only a comment", "  ; indented\n\n"] {
        let result = assemble(source);
        assert!(result.succeeded(), "{source:?}: {:#?}", result.diagnostics);
        let assembled = result.program.unwrap();
        assert!(assembled.instructions.is_empty());
        assert!(assembled.data.is_empty());
    }
}

#[test]
fn multiple_instructions_and_mixed_case_mnemonics() {
    let assembled = program("mov aX, 1\nAdD ax, 2\nsUb AX, 3\nhLt");
    assert_eq!(assembled.instructions.len(), 4);
    assert_eq!(assembled.instructions[0].mnemonic, Mnemonic::Mov);
    assert_eq!(assembled.instructions[1].mnemonic, Mnemonic::Add);
    assert_eq!(assembled.instructions[2].mnemonic, Mnemonic::Sub);
    assert_eq!(assembled.instructions[3].mnemonic, Mnemonic::Hlt);
    assert_eq!(assembled.instructions[0].text, "mov");
}

#[test]
fn arithmetic_program_lays_out_full_width_immediates() {
    let source = "MOV AX, 1234h\nMOV BX, 0002h\nADD AX, BX\nSUB AX, 0001h\nHLT";
    let assembled = program(source);
    assert_eq!(assembled.instructions.len(), 5);
    assert_eq!(
        assembled
            .instructions
            .iter()
            .map(|instruction| (instruction.address, instruction.size))
            .collect::<Vec<_>>(),
        vec![(0, 3), (3, 3), (6, 2), (8, 4), (12, 1)]
    );
    assert_eq!(assembled.entry, 0);
    assert_eq!(assembled.source_map.len(), 5);
    assert_eq!(assembled.source_map[2].address, 6);
    assert_eq!(assembled.source_map[2].span.line, 3);
}

#[test]
fn data_declarations_program_assigns_symbol_addresses() {
    let source =
        "A1: DB 10\nA2: DB 20\nA3: DW 1000\n\nstart:\nMOV SI, OFFSET A1\nMOV AX, 1234h\nHLT";
    let result = assemble(source);
    assert!(result.succeeded(), "{:#?}", result.diagnostics);
    let symbols = result.symbols;
    assert_eq!(symbols.len(), 4);
    assert_eq!(symbols[0].name, "A1");
    assert_eq!(symbols[0].address, 0);
    assert_eq!(symbols[0].size, 1);
    assert_eq!(symbols[1].name, "A2");
    assert_eq!(symbols[1].address, 1);
    assert_eq!(symbols[2].name, "A3");
    assert_eq!(symbols[2].address, 2);
    assert_eq!(symbols[2].size, 2);
    assert_eq!(symbols[3].name, "start");
    assert_eq!(symbols[3].address, 4);
    let assembled = result.program.unwrap();
    assert_eq!(
        assembled.instructions[0].operands[1],
        ResolvedOperand::Immediate {
            value: 0,
            size: Size::Word,
            offset_of: true
        }
    );
}

#[test]
fn labels_and_loops_program_records_the_loop_target() {
    let source = "MOV CX, 5\nMOV AX, 0\n\nL1:\nINC AX\nLOOP L1\n\nHLT";
    let assembled = program(source);
    assert_eq!(assembled.instructions.len(), 5);
    assert_eq!(assembled.instructions[2].address, 6);
    assert_eq!(assembled.instructions[3].address, 7);
    assert_eq!(assembled.instructions[4].address, 9);
    assert_eq!(assembled.instructions[4].size, 1);
    let loop_target = assembled
        .source_map
        .iter()
        .find(|entry| entry.span.line == 4);
    assert_eq!(loop_target.unwrap().address, 6);
}

#[test]
fn word_arithmetic_immediates_are_full_width() {
    let assembled = program("SUB AX, 1\nADD BX, -1\nCMP CX, 10\nADD AL, 1\nHLT");
    assert_eq!(
        assembled
            .instructions
            .iter()
            .map(|instruction| instruction.size)
            .collect::<Vec<_>>(),
        vec![4, 4, 4, 3, 1]
    );
    for instruction in &assembled.instructions[..3] {
        assert_eq!(instruction.operands[1].size(), Size::Word);
    }
    assert_eq!(assembled.instructions[3].operands[1].size(), Size::Byte);
}

#[test]
fn shifts_accept_only_one_or_cl() {
    let assembled = program("SHL AX, 1\nSHL AX, CL\nRCL AX, 1\nRCR AL, CL");
    assert_eq!(assembled.instructions.len(), 4);
    assert_eq!(assembled.instructions[0].size, 2);
    assert_eq!(assembled.instructions[1].size, 2);

    assert_has_code("SHL AX, 2", codes::UNSUPPORTED_FORM);
    assert_has_code(
        "DB 0\none: DB 0\nSHL AX, OFFSET one",
        codes::UNSUPPORTED_FORM,
    );
}

#[test]
fn sal_is_an_alias_for_shl_that_preserves_source_text() {
    let assembled = program("SAL AX, 1");
    assert_eq!(assembled.instructions[0].mnemonic, Mnemonic::Shl);
    assert_eq!(assembled.instructions[0].text, "SAL");
    assert_eq!(Mnemonic::from_name("sal"), Some(Mnemonic::Shl));
}

#[test]
fn conditional_jump_aliases_normalise_to_canonical_mnemonics() {
    let aliases = [
        ("JA", Mnemonic::Ja),
        ("JNBE", Mnemonic::Ja),
        ("JAE", Mnemonic::Jnc),
        ("JNB", Mnemonic::Jnc),
        ("JB", Mnemonic::Jc),
        ("JNAE", Mnemonic::Jc),
        ("JBE", Mnemonic::Jbe),
        ("JNA", Mnemonic::Jbe),
        ("JG", Mnemonic::Jg),
        ("JNLE", Mnemonic::Jg),
        ("JGE", Mnemonic::Jge),
        ("JNL", Mnemonic::Jge),
        ("JL", Mnemonic::Jl),
        ("JNGE", Mnemonic::Jl),
        ("JLE", Mnemonic::Jle),
        ("JNG", Mnemonic::Jle),
        ("JP", Mnemonic::Jp),
        ("JPE", Mnemonic::Jp),
        ("JNP", Mnemonic::Jnp),
        ("JPO", Mnemonic::Jnp),
        ("JE", Mnemonic::Je),
        ("JZ", Mnemonic::Je),
        ("JNE", Mnemonic::Jne),
        ("JNZ", Mnemonic::Jne),
    ];
    for (name, expected) in aliases {
        assert_eq!(Mnemonic::from_name(name), Some(expected), "{name}");
    }
}

#[test]
fn jcxz_and_loop_variants_are_two_byte_short_jumps() {
    let assembled = program("JCXZ done\nLOOP done\nLOOPE done\nLOOPNE done\ndone: HLT");
    assert_eq!(
        assembled
            .instructions
            .iter()
            .map(|instruction| instruction.size)
            .collect::<Vec<_>>(),
        vec![2, 2, 2, 2, 1]
    );
    let result = assemble(&format!("back:\n{}\nLOOPE back", "NOP\n".repeat(128)));
    assert!(result
        .diagnostics
        .iter()
        .any(|d| d.code == codes::JUMP_RANGE));
}

#[test]
fn positive_limitations_are_reported_explicitly() {
    assert_has_code("PUSH 5", codes::UNSUPPORTED_FORM);
    assert_has_code("SHL AX, 2", codes::UNSUPPORTED_FORM);
    assert_has_code("MOV CS, AX", codes::UNSUPPORTED_FORM);
    assert_has_code("MOV AX, ES:[BX]", codes::UNSUPPORTED_FORM);
    assert_has_code(".MODEL small", codes::UNSUPPORTED_DIRECTIVE);
    assert_has_code("ORG 100h", codes::UNSUPPORTED_DIRECTIVE);
    assert_has_code("FOOBAR AX", codes::UNKNOWN_INSTRUCTION);
    assert_has_code("COUNT EQU 5", codes::UNSUPPORTED_DIRECTIVE);
    assert_has_code("value DB 10", codes::INVALID_LABEL);
    assert_has_code("SHL AX, OFFSET done", codes::UNSUPPORTED_FORM);
    assert_has_code("CLC", codes::UNSUPPORTED_INSTRUCTION);
    assert_has_code("XCHG AX, BX", codes::UNSUPPORTED_INSTRUCTION);
    assert_has_code("MOV EAX, 1", codes::UNSUPPORTED_FORM);
    assert_has_code("MOV AX, IP", codes::UNSUPPORTED_FORM);
    assert_has_code("MOV AX, [EAX]", codes::UNSUPPORTED_FORM);
    assert_has_code("MOV DWORD PTR [BX], 1", codes::UNSUPPORTED_FORM);
    assert_has_code("JMP SHORT done\ndone: HLT", codes::UNSUPPORTED_FORM);
    assert_has_code("CALL FAR PTR done\ndone: RET", codes::UNSUPPORTED_FORM);
}

#[test]
fn immediate_ranges_are_checked() {
    assert_has_code("MOV AL, 300", codes::IMMEDIATE_RANGE);
    assert_has_code("MOV AX, 70000", codes::IMMEDIATE_RANGE);
    assert_has_code("INT 300", codes::IMMEDIATE_RANGE);
    assert_has_code("DB 300", codes::DATA_RANGE);
    assert_has_code("DW 70000", codes::DATA_RANGE);
}

#[test]
fn diagnostics_include_line_and_column() {
    let result = assemble("MOV AX, BX\n  MOV AL, AX");
    assert!(!result.succeeded());
    let diagnostic = &result.diagnostics[0];
    assert_eq!(diagnostic.span.line, 2);
    assert!(diagnostic.span.column >= 3);
}

#[test]
fn source_map_and_symbols_are_exposed_on_success() {
    let result = assemble("msg: DB 'hello'\nstart: MOV AX, OFFSET msg\nHLT");
    assert!(result.succeeded());
    assert_eq!(result.symbols[0].name, "msg");
    assert_eq!(result.symbols[0].address, 0);
    assert_eq!(result.program.as_ref().unwrap().source_map.len(), 5);
}

#[test]
fn every_supported_mnemonic_has_a_valid_form() {
    let source = r#"
        MOV AL, 1
        MOV AX, 1
        ADD AX, BX
        ADC AL, BL
        SUB AX, 1
        SBB AX, 1
        INC AX
        DEC BYTE PTR [BX]
        MUL AX
        IMUL BYTE PTR [BX]
        DIV BX
        IDIV WORD PTR [BX]
        CMP AX, BX
        NEG AX
        AND AX, BX
        OR AL, 1
        XOR AX, AX
        NOT AX
        SHL AX, 1
        SAL AX, 1
        SHR BYTE PTR [BX], 1
        SAR AX, CL
        ROL AX, 1
        ROR AX, CL
        RCL AX, 1
        RCR AL, CL
        JMP done
        JE done
        JZ done
        JNE done
        JNZ done
        JA done
        JNBE done
        JAE done
        JNB done
        JC done
        JNAE done
        JNC done
        JBE done
        JNA done
        JG done
        JNLE done
        JGE done
        JNL done
        JL done
        JNGE done
        JLE done
        JNG done
        JP done
        JPE done
        JNP done
        JPO done
        JO done
        JNO done
        JS done
        JNS done
        JCXZ done
        LOOP done
        LOOPE done
        LOOPZ done
        LOOPNE done
        LOOPNZ done
        PUSH AX
        POP BX
        CALL done
        RET
        NOP
        HLT
        INT 21h
    done:
        HLT
    "#;
    let assembled = program(source);
    assert_eq!(assembled.instructions.len(), 70);
}

#[test]
fn supports_direct_symbol_memory_and_displacements() {
    let result =
        assemble("A: DB 1\nMOV AX, [A]\nMOV [A], AX\nMOV AX, [BX-2]\nMOV BYTE PTR [BP+DI+4], 1");
    assert!(result.succeeded(), "{:#?}", result.diagnostics);
    let assembled = result.program.unwrap();
    let ResolvedOperand::Memory {
        direct_address,
        displacement,
        ..
    } = &assembled.instructions[0].operands[1]
    else {
        panic!("expected memory");
    };
    assert_eq!(*direct_address, Some(0));
    assert_eq!(*displacement, 0);
    assert_eq!(assembled.instructions[2].size, 3);
    assert_eq!(assembled.instructions[3].size, 4);
}

#[test]
fn accepts_labels_on_the_same_line_as_a_statement() {
    let assembled = program("start: MOV AX, 1\nnext: NOP\nJMP start");
    assert_eq!(assembled.instructions[0].address, 0);
    assert_eq!(assembled.instructions[1].address, 3);
    assert_eq!(assembled.instructions[2].address, 4);
}

#[test]
fn rejects_segment_override_prefixes_clearly() {
    for source in [
        "MOV AX, ES:[BX]",
        "MOV AX, [ES:BX]",
        "MOV WORD PTR ES:[BX], 1",
    ] {
        assert_has_code(source, codes::UNSUPPORTED_FORM);
    }
}

#[test]
fn short_jump_range_is_checked_in_both_directions() {
    let source = format!("back:\n{}\nJE back", "NOP\n".repeat(128));
    let result = assemble(&source);
    assert!(!result.succeeded());
    assert!(result
        .diagnostics
        .iter()
        .any(|d| d.code == codes::JUMP_RANGE));
}

#[test]
fn call_supports_register_and_memory_targets() {
    let assembled = program("CALL AX\nCALL WORD PTR [BX]\nCALL done\ndone:\nRET");
    assert_eq!(assembled.instructions[0].size, 2);
    assert_eq!(assembled.instructions[1].size, 2);
    assert_eq!(assembled.instructions[2].size, 3);
    assert_eq!(assembled.instructions[3].size, 1);
}

#[test]
fn symbols_are_case_insensitive() {
    let assembled = program("Here: DB 10\nMOV AX, OFFSET here");
    let ResolvedOperand::Immediate { value, .. } = assembled.instructions[0].operands[1] else {
        panic!("expected immediate");
    };
    assert_eq!(value, 0);
}

#[test]
fn data_declarations_can_reference_labels() {
    let result = assemble("A: DB 65\npointer: DW OFFSET A\naddr: DW A");
    assert!(result.succeeded(), "{:#?}", result.diagnostics);
    let assembled = result.program.unwrap();
    assert_eq!(assembled.data[1].values, vec![ResolvedDataValue::Word(0)]);
    assert_eq!(assembled.data[2].values, vec![ResolvedDataValue::Word(0)]);
}

#[test]
fn near_jump_can_wrap_within_the_segment() {
    let result = assemble("JMP 0FFFFh");
    assert!(result.succeeded(), "{:#?}", result.diagnostics);
    assert_eq!(result.program.unwrap().instructions[0].size, 3);
}

#[test]
fn reserved_names_cannot_be_labels() {
    for source in ["AX: DB 1", "MOV: NOP", "BYTE: DB 1"] {
        assert_has_code(source, codes::RESERVED_SYMBOL);
    }
}

#[test]
fn reports_program_larger_than_one_segment() {
    let source = format!("huge: DB \"{}\"", "a".repeat(65_537));
    let result = assemble(&source);
    assert!(!result.succeeded());
    assert!(result
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == codes::PROGRAM_TOO_LARGE));
}

#[test]
fn recovers_after_an_invalid_instruction_line() {
    let result = assemble("MOV AX\nMOV BX, CX\nHLT");
    assert!(!result.succeeded());
    assert_eq!(result.error_count(), 1);
    assert_eq!(result.diagnostics[0].code, codes::OPERAND_COUNT);
    assert_eq!(result.diagnostics[0].span.line, 1);
}

#[test]
fn string_length_defines_data_symbol_size() {
    let result = assemble("msg: DB 'hello'");
    assert!(result.succeeded(), "{:#?}", result.diagnostics);
    assert_eq!(result.symbols[0].size, 5);
    assert_eq!(result.program.unwrap().data[0].size, 5);
}

#[test]
fn immediate_word_boundary_is_checked() {
    assert_has_code("MOV AX, 65536", codes::IMMEDIATE_RANGE);
    assert!(assemble("MOV AX, 65535").succeeded());
    assert!(assemble("MOV AX, -32768").succeeded());
}

#[test]
fn forward_data_references_are_resolved() {
    let result = assemble("address: DW OFFSET later\nlater: DB 1");
    assert!(result.succeeded(), "{:#?}", result.diagnostics);
    let assembled = result.program.unwrap();
    assert_eq!(assembled.data[0].values, vec![ResolvedDataValue::Word(2)]);
}

#[test]
fn huge_symbol_addends_do_not_overflow() {
    let result = assemble("A: DB 1\nMOV AX, OFFSET A + 9223372036854775807");
    assert!(!result.succeeded());
    assert!(result
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == codes::IMMEDIATE_RANGE));
}

#[test]
fn resolved_memory_preserves_layout_displacement_width() {
    let assembled = program(
        "value: DB 0\nMOV AX, [BX]\nMOV AX, [BP]\nMOV AX, [BX+127]\nMOV AX, [BX+128]\nMOV AX, [BX+value]\nMOV AX, [value]",
    );
    let widths: Vec<u8> = assembled
        .instructions
        .iter()
        .map(|instruction| match &instruction.operands[1] {
            ResolvedOperand::Memory {
                displacement_bytes, ..
            } => *displacement_bytes,
            _ => panic!("expected memory operand"),
        })
        .collect();
    assert_eq!(widths, [0, 1, 1, 2, 2, 2]);
}

#[test]
fn colonless_labels_are_reported_once_and_the_program_still_lays_out() {
    // The README's own data example used to be written without colons.
    let result = assemble("count DB 10\nvalues DW 1000, -2, ?\nmsg DB 'Hi', 13, 10, 0");
    assert!(!result.succeeded());
    let label_errors: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == codes::INVALID_LABEL)
        .collect();
    assert_eq!(label_errors.len(), 3, "{:#?}", result.diagnostics);
    // Recovery kept the labels and the declarations, so only the colons are
    // missing: the rest of the source is not reported as broken.
    let names: Vec<_> = result.symbols.iter().map(|symbol| &symbol.name).collect();
    assert_eq!(names, ["count", "values", "msg"]);

    let assembled = program("count: DB 10\nvalues: DW 1000, -2, ?\nmsg: DB 'Hi', 13, 10, 0");
    assert_eq!(assembled.data.len(), 3);
    assert_eq!(assembled.data[0].size, 1);
    assert_eq!(assembled.data[1].size, 6);
    assert_eq!(assembled.data[2].size, 5);
}

#[test]
fn segment_to_segment_mov_points_at_the_real_idiom() {
    // There is no 8086 encoding for MOV Sreg, Sreg; 8E/8C take an r/m16.
    for source in ["MOV DS, CS", "MOV ES, CS", "MOV DS, ES"] {
        let result = assemble(source);
        assert!(!result.succeeded(), "{source} must be rejected");
        let diagnostic = &result.diagnostics[0];
        assert_eq!(diagnostic.code, codes::OPERAND_TYPE);
        assert!(
            diagnostic.message.contains("MOV AX, CS"),
            "{}",
            diagnostic.message
        );
    }
    // The sequences the diagnostic recommends really assemble.
    assert!(assemble("MOV AX, CS\nMOV DS, AX").succeeded());
    assert!(assemble("PUSH CS\nPOP DS").succeeded());
}

#[test]
fn negative_absolute_jump_targets_are_range_errors_not_wrapped_addresses() {
    for source in ["JMP -1", "CALL -5", "JE -1", "JMP 70000"] {
        let result = assemble(source);
        assert!(!result.succeeded(), "{source} must be rejected");
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == codes::IMMEDIATE_RANGE),
            "{source}: {:#?}",
            result.diagnostics
        );
    }
    assert!(assemble("JMP 0FFFFh").succeeded());
    assert!(assemble("here: JMP here").succeeded());
}

#[test]
fn based_displacements_accept_the_same_16_bit_range_as_a_direct_address() {
    assert!(assemble("MOV AX, [0FFFFh]").succeeded());
    assert!(assemble("MOV AX, [BX+0FFFFh]").succeeded());
    assert!(assemble("MOV AX, [BP-1]").succeeded());
    assert_has_code("MOV AX, [BX+70000]", codes::IMMEDIATE_RANGE);
    assert_has_code("MOV AX, [-32769]", codes::IMMEDIATE_RANGE);
}

#[test]
fn post_8086_mnemonics_are_unknown_rather_than_pending() {
    // PUSHA/ENTER/BOUND/ARPL do not exist on the 8086, so they are not
    // "not supported yet" the way an unimplemented 8086 instruction is.
    for source in ["PUSHA", "ENTER 8, 0", "BOUND AX, [BX]", "ARPL AX, BX"] {
        assert_has_code(source, codes::UNKNOWN_INSTRUCTION);
    }
    for source in ["XCHG AX, BX", "TEST AX, BX", "LEA AX, [BX]"] {
        assert_has_code(source, codes::UNSUPPORTED_INSTRUCTION);
    }
}

#[test]
fn brackets_stay_balanced_across_a_line_break() {
    // A separator lets the operand continue on the next line...
    let assembled = program("MOV AX, [BX +\nSI]\nMOV BX, [SI +\n 4]");
    assert_eq!(assembled.instructions.len(), 2);
    let ResolvedOperand::Memory { base, index, .. } = &assembled.instructions[0].operands[1] else {
        panic!("expected memory");
    };
    assert_eq!((*base, *index), (Some(Register::Bx), Some(Register::Si)));
    // ...but an unclosed bracket without one is still an error.
    assert_has_code("MOV AX, [BX", codes::EXPECTED_BRACKET);
    assert_has_code("MOV AX, [BX SI]", codes::EXPECTED_BRACKET);
}

#[test]
fn segment_override_is_reported_once_by_the_shared_helper() {
    for source in [
        "MOV AX, ES:[BX]",
        "MOV AX, [ES:BX]",
        "MOV WORD PTR ES:[BX], 1",
        "MOV AX, DS:value\nvalue: DB 1",
    ] {
        let result = assemble(source);
        let overrides: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.message.contains("segment override"))
            .collect();
        assert_eq!(overrides.len(), 1, "{source}: {:#?}", result.diagnostics);
    }
}

#[test]
fn directive_example_from_the_readme_assembles() {
    let result = assemble(
        "count: DB 10\nvalues: DW 1000, -2, ?\nmsg: DB 'Hi', 13, 10, 0\nptr: DW OFFSET msg\nMOV AX, 1",
    );
    assert!(result.succeeded(), "{:#?}", result.diagnostics);
    let assembled = result.program.unwrap();
    assert_eq!(assembled.data.len(), 4);
    assert_eq!(assembled.instructions.len(), 1);
}
