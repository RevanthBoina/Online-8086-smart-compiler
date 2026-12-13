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

#[test]
fn decoded_families_match_encoded_mnemonics_and_lengths() {
    let sources = [
        "MOV AX, BX",
        "MOV [BP+SI+4], AX",
        "MOV AX, [1234h]",
        "MOV BYTE PTR [BX], 5",
        "MOV DS, AX",
        "MOV AX, DS",
        "ADD AX, BX",
        "ADC AX, 2",
        "SUB AX, BX",
        "SBB AL, 1",
        "AND AX, BX",
        "OR AX, BX",
        "XOR AX, BX",
        "CMP AX, 42",
        "INC AX",
        "DEC AL",
        "NOT AX",
        "NEG AX",
        "MUL BX",
        "IMUL BX",
        "DIV BX",
        "IDIV BX",
        "SHL AX, 1",
        "SHR AX, CL",
        "SAR AX, 1",
        "ROL AX, 1",
        "ROR AX, CL",
        "RCL AX, 1",
        "RCR AX, 1",
        "PUSH ES",
        "POP CS",
        "PUSH [BX]",
        "POP [BX]",
        "CALL AX",
        "JMP [BX]",
        "RET 4",
        "INT 21h",
        "NOP",
        "HLT",
        "start: JNE start",
        "start: CALL start",
        "start: JMP start",
        "start: LOOP start",
        "start: LOOPE start",
        "start: LOOPNE start",
        "start: JCXZ start",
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
        let instruction = &program.instructions[0];
        let decoded = decode(&encoded.bytes, instruction.address).unwrap();
        assert_eq!(decoded.mnemonic, instruction.mnemonic, "{source}");
        assert_eq!(decoded.length, instruction.size as usize, "{source}");
        assert_eq!(decoded.operands, instruction.operands, "operands: {source}");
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
    let branch = decode(&[0x75, 0xfc], 2).unwrap();
    assert!(matches!(
        branch.operands[0],
        ResolvedOperand::Immediate { value: 0, .. }
    ));
    assert!(matches!(
        decode(&[0xb8, 0x34], 0),
        Err(DecodeError::Truncated { .. })
    ));
    assert!(matches!(
        decode(&[0x60], 0),
        Err(DecodeError::InvalidOpcode { opcode: 0x60 })
    ));
    assert!(matches!(
        decode(&[0xc7, 0xc8, 0, 0], 0),
        Err(DecodeError::InvalidEncoding { .. })
    ));
}

#[test]
fn every_encoded_instruction_decodes_to_itself() {
    // Encode a program, then decode it byte by byte: each decoded instruction
    // must match the assembled one in mnemonic and length. This ties the
    // encoder and decoder tables together without a hand-written matrix.
    let source = "MOV AX, 1234h\nMOV BX, AX\nADD AX, BX\nSUB AX, 1\n\
                  MOV WORD PTR [20h], AX\nMOV AL, [BX+SI+4]\nPUSH AX\nPOP BX\n\
                  INC AX\nDEC BX\nMUL BL\nNEG AX\nSHL AX, 1\nSHR BL, CL\n\
                  JMP 10h\nJE 10h\nCALL 10h\nRET\nHLT";
    let program = {
        let result = assemble(source);
        assert!(result.succeeded(), "{:#?}", result.diagnostics);
        result.program.unwrap()
    };
    let image = encode(&program).unwrap();
    let mut offset = 0usize;
    for instruction in &program.instructions {
        let decoded = decode(&image.bytes[offset..], offset as u16)
            .unwrap_or_else(|error| panic!("decode failed at {offset}: {error:?}"));
        assert_eq!(
            (decoded.mnemonic, decoded.length),
            (instruction.mnemonic, instruction.size as usize),
            "at offset {offset} ({})",
            instruction.text
        );
        offset += decoded.length;
    }
}

#[test]
fn decoding_reports_truncation_and_invalid_opcodes() {
    assert!(matches!(
        decode(&[0xb8, 0x34], 0),
        Err(DecodeError::Truncated { .. })
    ));
    assert!(matches!(
        decode(&[0xd6], 0),
        Err(DecodeError::InvalidOpcode { opcode: 0xd6 })
    ));
}
