use assembly_engine::{assemble, encoder::encode, memory::Memory};

#[test]
fn encoded_image_loads_code_and_data_at_segment_origin() {
    let result = assemble("MOV AX, 1234h\nHLT\nvalue: DB 0ABh, 0CDh\nwordval: DW 1234h");
    assert!(result.succeeded(), "{:?}", result.diagnostics);
    let mut image = encode(&result.program.unwrap()).unwrap();
    image.origin = 0x10;
    let mut memory = Memory::new();
    memory.load_encoded_image(&image, 0x1000).unwrap();
    for (offset, expected) in image.bytes.iter().enumerate() {
        assert_eq!(memory.read_byte(0x1000, 0x10 + offset as u16), *expected);
    }
    assert_eq!(memory.read_byte(0x1000, 0), 0);
    assert!(memory.take_changes().is_empty());
}

#[test]
fn overlong_image_is_rejected_before_any_write() {
    let result = assemble("HLT");
    let mut image = encode(&result.program.unwrap()).unwrap();
    image.origin = 0xffff;
    image.bytes.push(0x90);
    let mut memory = Memory::new();
    assert!(memory.load_encoded_image(&image, 0).is_err());
    assert_eq!(memory.read_byte(0, 0xffff), 0);
}
