use assembly_engine::decoder::{decode, DecodeError};
use assembly_engine::instruction::{Mnemonic, Register, ResolvedOperand, Size};
use assembly_engine::{assemble, encoder::encode};

#[test]
fn golden_program_decodes_from_bytes() {
    let bytes = [0xb8, 0x34, 0x12, 0xbb, 0x02, 0x00, 0x01, 0xd8, 0xf4];
    let mut address = 0;
    let expected = [Mnemonic::Mov, Mnemonic::Mov, Mnemonic::Add, Mnemonic::Hlt];
    for mnemonic in expected {
        let result = decode(&bytes[address..], address as u16).unwrap();
        assert_eq!(result.mnemonic, mnemonic);
        address += result.length;
    }
    assert_eq!(address, bytes.len());
    let mov = decode(&bytes, 0).unwrap();
    assert_eq!(
        mov.operands,
        vec![
            ResolvedOperand::Register(Register::Ax),
            ResolvedOperand::Immediate {
                value: 0x1234,
                size: Size::Word,
                offset_of: false
            }
        ]
    );
}

fn normalize_operand(operand: &ResolvedOperand) -> ResolvedOperand {
    match operand {
        ResolvedOperand::Immediate { value, size, .. } => ResolvedOperand::Immediate {
            value: *value,
            size: *size,
            offset_of: false,
        },
        other => other.clone(),
    }
}

#[test]
fn decoded_families_match_encoded_mnemonics_and_lengths() {
    let sources = [
        // Data transfer: register, immediate, direct/indexed/base+disp/segment MOV.
        concat!(
            "buf: DB 1, 2\n",
            "MOV AX, BX\n",
            "MOV AL, 0ABh\n",
            "MOV AX, 1234h\n",
            "MOV AX, OFFSET buf\n",
            "MOV [BP+SI+4], AX\n",
            "MOV [BX-2], AL\n",
            "MOV [BX+128], AX\n",
            "MOV AX, [1234h]\n",
            "MOV BYTE PTR [BX], 5\n",
            "MOV WORD PTR [DI], 1234h\n",
            "MOV DS, AX\n",
            "MOV AX, DS\n",
            "MOV [BX], ES",
        ),
        // Arithmetic and logical.
        concat!(
            "ADD AX, BX\n",
            "ADD [BX], AL\n",
            "ADC AX, 2\n",
            "SUB AX, BX\n",
            "SBB AL, 1\n",
            "CMP AX, 42\n",
            "AND AX, BX\n",
            "OR AX, [SI]\n",
            "XOR [DI+2], AX",
        ),
        // Unary and multiplication/division.
        concat!(
            "INC AX\n",
            "INC BYTE PTR [BX]\n",
            "DEC AL\n",
            "DEC BX\n",
            "NOT AX\n",
            "NEG AL\n",
            "MUL BX\n",
            "IMUL BL\n",
            "DIV BX\n",
            "IDIV BYTE PTR [BX]",
        ),
        // Shift and rotate.
        concat!(
            "SHL AX, 1\n",
            "SAL AL, CL\n",
            "SHR AX, CL\n",
            "SAR AX, 1\n",
            "ROL AX, 1\n",
            "ROR AX, CL\n",
            "RCL AX, 1\n",
            "RCR AL, 1",
        ),
        // Stack and system.
        concat!(
            "PUSH ES\n",
            "PUSH CS\n",
            "PUSH SS\n",
            "PUSH DS\n",
            "POP ES\n",
            "POP CS\n",
            "POP SS\n",
            "POP DS\n",
            "PUSH AX\n",
            "POP BX\n",
            "PUSH [BX]\n",
            "POP [BX]\n",
            "INT 21h\n",
            "IRET\n",
            "PUSHF\n",
            "POPF\n",
            "CLI\n",
            "STI\n",
            "CLD\n",
            "STD\n",
            "NOP\n",
            "HLT",
        ),
        // Control transfer: direct/indirect JMP/CALL, RET, conditional jumps, LOOP.
        concat!(
            "start: NOP\n",
            "JO start\n",
            "JNO start\n",
            "JC start\n",
            "JNC start\n",
            "JE start\n",
            "JNE start\n",
            "JBE start\n",
            "JA start\n",
            "JS start\n",
            "JNS start\n",
            "JP start\n",
            "JNP start\n",
            "JL start\n",
            "JGE start\n",
            "JLE start\n",
            "JG start\n",
            "LOOP start\n",
            "LOOPE start\n",
            "LOOPNE start\n",
            "JCXZ start\n",
            "CALL start\n",
            "JMP start\n",
            "CALL AX\n",
            "JMP [BX]\n",
            "RET\n",
            "RET 4",
        ),
    ];
    for source in sources {
        let assembled = assemble(source);
        assert!(
            assembled.succeeded(),
            "{source}: {:?}",
            assembled.diagnostics
        );
        let program = assembled.program.unwrap();
        let encoded = encode(&program).unwrap();
        assert_eq!(
            encoded.instructions.len(),
            program.instructions.len(),
            "instruction count mismatch: {source}"
        );
        for (instruction, encoded_ins) in program.instructions.iter().zip(&encoded.instructions) {
            assert_eq!(encoded_ins.address, instruction.address, "{source}");
            assert_eq!(
                encoded_ins.bytes.len(),
                instruction.size as usize,
                "size mismatch for {} in {source}",
                instruction.text
            );
            let offset = usize::from(encoded_ins.address - encoded.origin);
            let end = offset + encoded_ins.bytes.len();
            assert_eq!(
                &encoded.bytes[offset..end],
                encoded_ins.bytes.as_slice(),
                "flat image bytes mismatch for {} in {source}",
                instruction.text
            );
            // Decode from the actual encoded image starting at the instruction address.
            let decoded = decode(&encoded.bytes[offset..], instruction.address).unwrap();
            assert_eq!(
                decoded.mnemonic, instruction.mnemonic,
                "{}",
                instruction.text
            );
            assert_eq!(
                decoded.length, instruction.size as usize,
                "{}",
                instruction.text
            );
            let expected_operands: Vec<_> =
                instruction.operands.iter().map(normalize_operand).collect();
            assert_eq!(decoded.operands, expected_operands, "{}", instruction.text);

            // Verify encoder ModR/M and immediate/displacement field metadata.
            if let Some(modrm_offset) = encoded_ins.modrm_offset {
                assert!(
                    modrm_offset < encoded_ins.bytes.len(),
                    "{}",
                    instruction.text
                );
            }
            for field in &encoded_ins.fields {
                let width_bytes = usize::from(field.width / 8);
                assert!(
                    field.offset + width_bytes <= encoded_ins.bytes.len(),
                    "{}",
                    instruction.text
                );
                let slice = &encoded_ins.bytes[field.offset..field.offset + width_bytes];
                match field.kind {
                    "immediate" if width_bytes == 2 => {
                        let raw = u16::from_le_bytes([slice[0], slice[1]]);
                        assert_eq!(raw, field.value as u16, "{}", instruction.text);
                    }
                    "immediate" => assert_eq!(slice[0], field.value as u8, "{}", instruction.text),
                    "address" => {
                        let raw = u16::from_le_bytes([slice[0], slice[1]]);
                        assert_eq!(i64::from(raw), field.value, "{}", instruction.text);
                    }
                    "displacement" if width_bytes == 1 => {
                        assert_eq!(
                            i64::from(slice[0] as i8),
                            field.value,
                            "{}",
                            instruction.text
                        );
                    }
                    "displacement" => {
                        let raw = i16::from_le_bytes([slice[0], slice[1]]);
                        assert_eq!(i64::from(raw), field.value, "{}", instruction.text);
                    }
                    "relative" if width_bytes == 1 => {
                        assert_eq!(
                            i64::from(slice[0] as i8),
                            field.value,
                            "{}",
                            instruction.text
                        );
                    }
                    "relative" => {
                        let raw = i16::from_le_bytes([slice[0], slice[1]]);
                        assert_eq!(i64::from(raw), field.value, "{}", instruction.text);
                    }
                    _ => {}
                }
            }
        }
    }
}

#[test]
fn handles_signed_displacement_relative_targets_and_errors() {
    let decoded = decode(&[0x8b, 0x47, 0xfe], 0).unwrap();
    assert!(matches!(
        decoded.operands[1],
        ResolvedOperand::Memory {
            base: Some(Register::Bx),
            displacement: -2,
            displacement_bytes: 1,
            ..
        }
    ));
    let disp16 = decode(&[0x8b, 0x87, 0x00, 0x80], 0).unwrap();
    assert!(matches!(
        disp16.operands[1],
        ResolvedOperand::Memory {
            base: Some(Register::Bx),
            displacement: -32768,
            displacement_bytes: 2,
            ..
        }
    ));
    let branch_back = decode(&[0x75, 0xfc], 2).unwrap();
    assert!(matches!(
        branch_back.operands[0],
        ResolvedOperand::Immediate { value: 0, .. }
    ));
    let branch_fwd = decode(&[0x74, 0x06], 0x10).unwrap();
    assert!(matches!(
        branch_fwd.operands[0],
        ResolvedOperand::Immediate { value: 0x18, .. }
    ));
    let call_back = decode(&[0xe8, 0xfb, 0xff], 5).unwrap();
    assert!(matches!(
        call_back.operands[0],
        ResolvedOperand::Immediate { value: 3, .. }
    ));
    assert!(matches!(
        decode(&[0xb8, 0x34], 0),
        Err(DecodeError::Truncated { .. })
    ));
    for opcode in [0x60u8, 0x62, 0xc8, 0xf1] {
        assert!(matches!(
            decode(&[opcode], 0),
            Err(DecodeError::InvalidOpcode { opcode: found }) if found == opcode
        ));
    }
    for invalid in [
        &[0xc7u8, 0xc8, 0, 0][..], // MOV rm, imm with reg != 0
        &[0x8e, 0xc8],             // MOV CS, AX
        &[0x8f, 0xc8],             // POP with reg != 0
        &[0xf7, 0xc0],             // TEST/invalid reg field 0 in F7
        &[0xd1, 0xf0],             // Shift reg field 6
        &[0xfe, 0xd0],             // FE reg field 2 (CALL invalid for 8-bit)
    ] {
        assert!(
            matches!(decode(invalid, 0), Err(DecodeError::InvalidEncoding { .. })),
            "expected InvalidEncoding for {invalid:02X?}"
        );
    }
}

#[test]
fn decodes_interrupt_and_flag_control_opcodes() {
    let expected = [
        (0xcfu8, Mnemonic::Iret),
        (0x9c, Mnemonic::Pushf),
        (0x9d, Mnemonic::Popf),
        (0xfa, Mnemonic::Cli),
        (0xfb, Mnemonic::Sti),
        (0xfc, Mnemonic::Cld),
        (0xfd, Mnemonic::Std),
    ];
    for (opcode, mnemonic) in expected {
        let decoded = decode(&[opcode], 0).unwrap();
        assert_eq!(decoded.mnemonic, mnemonic);
        assert_eq!(decoded.length, 1);
        assert!(decoded.operands.is_empty());
    }
}
