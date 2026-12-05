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
