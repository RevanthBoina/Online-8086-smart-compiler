use assembly_engine::{assemble, encoder::encode};

fn bytes(source: &str) -> Vec<u8> {
    let result = assemble(source);
    assert!(result.succeeded(), "{:#?}", result.diagnostics);
    encode(&result.program.unwrap()).unwrap().bytes
}

#[test]
fn golden_flat_image() {
    let result = assemble(
        "MOV AX, 1234h\nMOV BX, AX\nADD AX, BX\nHLT\nvalue: DB 0ABh, 0CDh\nwordval: DW 1234h",
    );
    assert!(result.succeeded(), "{:#?}", result.diagnostics);
    let encoded = encode(&result.program.unwrap()).unwrap();
    assert_eq!(
        encoded.bytes,
        [0xb8, 0x34, 0x12, 0x89, 0xc3, 0x01, 0xd8, 0xf4, 0xab, 0xcd, 0x34, 0x12]
    );
    assert_eq!(
        (
            encoded.origin,
            encoded.entry,
            encoded.code_size,
            encoded.data_size
        ),
        (0, 0, 8, 4)
    );
}

#[test]
fn encodes_addressing_and_full_width_immediates() {
    assert_eq!(
        bytes("MOV AX, [BP]\nMOV [BX+SI+128], AX\nADD WORD PTR [BX], 1\nPOP CS"),
        [0x8b, 0x46, 0x00, 0x89, 0x80, 0x80, 0x00, 0x81, 0x07, 0x01, 0x00, 0x0f]
    );
}

#[test]
fn encodes_relative_branches() {
    assert_eq!(
        bytes("start: NOP\nJNE start\nCALL start\nJMP start"),
        [0x90, 0x75, 0xfd, 0xe8, 0xfa, 0xff, 0xe9, 0xf7, 0xff]
    );
}

#[test]
fn encodes_arithmetic_unary_and_shift_groups() {
    let cases: &[(&str, &[u8])] = &[
        ("ADD AX, 1", &[0x81, 0xc0, 1, 0]),
        ("ADC AL, 1", &[0x80, 0xd0, 1]),
        ("SUB AX, BX", &[0x29, 0xd8]),
        ("SBB AX, [BX]", &[0x1b, 0x07]),
        ("AND AX, BX", &[0x21, 0xd8]),
        ("OR AX, BX", &[0x09, 0xd8]),
        ("XOR AX, BX", &[0x31, 0xd8]),
        ("CMP AX, BX", &[0x39, 0xd8]),
        ("INC AX", &[0x40]),
        ("DEC AL", &[0xfe, 0xc8]),
        ("NOT AX", &[0xf7, 0xd0]),
        ("NEG AL", &[0xf6, 0xd8]),
        ("MUL BX", &[0xf7, 0xe3]),
        ("IMUL BX", &[0xf7, 0xeb]),
        ("DIV BX", &[0xf7, 0xf3]),
        ("IDIV BX", &[0xf7, 0xfb]),
        ("ROL AX, 1", &[0xd1, 0xc0]),
        ("ROR AX, CL", &[0xd3, 0xc8]),
        ("RCL AX, 1", &[0xd1, 0xd0]),
        ("RCR AX, 1", &[0xd1, 0xd8]),
        ("SAL AX, 1", &[0xd1, 0xe0]),
        ("SHR AX, 1", &[0xd1, 0xe8]),
        ("SAR AX, 1", &[0xd1, 0xf8]),
    ];
    for &(source, expected) in cases {
        assert_eq!(bytes(source), expected, "{source}");
    }
}

#[test]
fn encodes_all_effective_address_forms() {
    let cases: &[(&str, &[u8])] = &[
        ("MOV AX, [BX+SI]", &[0x8b, 0x00]),
        ("MOV AX, [BX+DI]", &[0x8b, 0x01]),
        ("MOV AX, [BP+SI]", &[0x8b, 0x42, 0x00]),
        ("MOV AX, [BP+DI]", &[0x8b, 0x43, 0x00]),
        ("MOV AX, [SI]", &[0x8b, 0x04]),
        ("MOV AX, [DI]", &[0x8b, 0x05]),
        ("MOV AX, [BP]", &[0x8b, 0x46, 0x00]),
        ("MOV AX, [BX]", &[0x8b, 0x07]),
        ("MOV AX, [1234h]", &[0x8b, 0x06, 0x34, 0x12]),
        ("MOV AX, [BX-2]", &[0x8b, 0x47, 0xfe]),
        ("MOV AX, [BX+128]", &[0x8b, 0x87, 0x80, 0x00]),
        ("value: DB 0\nMOV AX, [BX+value]", &[0, 0x8b, 0x87, 0, 0]),
    ];
    for &(source, expected) in cases {
        assert_eq!(bytes(source), expected, "{source}");
    }
}

#[test]
fn encodes_stack_calls_and_data() {
    assert_eq!(bytes("PUSH ES\nPUSH CS\nPUSH SS\nPUSH DS\nPOP ES\nPOP CS\nPOP SS\nPOP DS\nPUSH [BX]\nPOP [BX]\nCALL AX\nJMP [BX]\nRET 4\nINT 21h\nDB 'AB', ?\nDW 1234h, ?"), [0x06,0x0e,0x16,0x1e,0x07,0x0f,0x17,0x1f,0xff,0x37,0x8f,0x07,0xff,0xd0,0xff,0x27,0xc2,0x04,0x00,0xcd,0x21,0x41,0x42,0x00,0x34,0x12,0x00,0x00]);
}

#[test]
fn source_values_come_from_the_assembler() {
    let assembled = assemble("value: DB -1\nMOV AX, OFFSET value\nMOV BL, 0FFh");
    assert!(assembled.succeeded(), "{:#?}", assembled.diagnostics);
    let image = encode(&assembled.program.unwrap()).unwrap();
    assert!(image
        .source_values
        .iter()
        .any(|v| v.value == -1 && v.size.bits() == 8 && v.span.line == 1));
    assert!(image
        .source_values
        .iter()
        .any(|v| v.value == 0 && v.address && v.span.line == 2));
    assert!(image
        .source_values
        .iter()
        .any(|v| v.value == 255 && v.size.bits() == 8 && v.span.line == 3));
}

#[test]
fn rejects_size_mismatch_and_cs_write_with_source_location() {
    let assembled = assemble("MOV AX, 1\nHLT");
    let mut bad_size = assembled.program.clone().unwrap();
    bad_size.instructions[0].size = 2;
    let err = encode(&bad_size).unwrap_err();
    assert_eq!(err.address, 0);
    assert_eq!(err.span.line, 1);
    assert!(err.message.contains("encoded 3 bytes"), "{}", err.message);

    let mov_regs = assemble("MOV AX, BX").program.unwrap();
    let mut bad_cs = mov_regs;
    bad_cs.instructions[0].operands[0] = assembly_engine::instruction::ResolvedOperand::Register(
        assembly_engine::instruction::Register::Cs,
    );
    let err = encode(&bad_cs).unwrap_err();
    assert_eq!(err.address, 0);
    assert_eq!(err.span.line, 1);
}

#[test]
fn encodes_interrupt_and_flag_control_opcodes() {
    let assembled = assemble("IRET\nPUSHF\nPOPF\nCLI\nSTI\nCLD\nSTD");
    assert!(assembled.succeeded(), "{:?}", assembled.diagnostics);
    let image = encode(&assembled.program.unwrap()).unwrap();
    assert_eq!(image.bytes, vec![0xcf, 0x9c, 0x9d, 0xfa, 0xfb, 0xfc, 0xfd]);
    for instruction in &image.instructions {
        assert_eq!(instruction.bytes.len(), 1);
    }
}
