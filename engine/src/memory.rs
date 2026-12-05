//! Flat 1 MiB 8086 memory with segment-offset addressing.
//!
//! A physical address is `((segment << 4) + offset) & 0xFFFFF`. Word accesses
//! are little-endian and wrap within the 16-bit offset before the final
//! 20-bit truncation: writing a word at offset `FFFFh` places its second byte
//! at offset `0000h` of the same segment.
//!
//! Memory starts zeroed. Program data is copied in by [`Memory::load_program`];
//! reserved (`?`) data bytes and all addresses outside declared data remain
//! zero. Code is not copied into memory because the engine executes the
//! assembled IR directly.

use crate::encoder::EncodedProgram;
use crate::instruction::{AssembledProgram, ResolvedDataValue};

pub const MEMORY_SIZE: usize = 0x10_0000;
pub const ADDRESS_MASK: u32 = 0x0F_FFFF;

/// One byte changed by an instruction, recorded for the step history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryChange {
    /// Physical address in the 1 MiB address space.
    pub address: u32,
    pub before: u8,
    pub after: u8,
}

/// The 8086's one-megabyte byte-addressable memory.
#[derive(Clone)]
pub struct Memory {
    bytes: Box<[u8]>,
    changes: Vec<MemoryChange>,
}

impl Default for Memory {
    fn default() -> Self {
        Self::new()
    }
}

impl Memory {
    pub fn new() -> Self {
        Self {
            bytes: vec![0; MEMORY_SIZE].into_boxed_slice(),
            changes: Vec::new(),
        }
    }

    pub fn read_physical_byte(&self, address: u32) -> u8 {
        self.bytes[(address & ADDRESS_MASK) as usize]
    }

    pub fn write_physical_byte(&mut self, address: u32, value: u8) {
        let address = address & ADDRESS_MASK;
        let before = self.bytes[address as usize];
        if before != value {
            self.bytes[address as usize] = value;
            self.changes.push(MemoryChange {
                address,
                before,
                after: value,
            });
        }
    }

    pub fn read_byte(&self, segment: u16, offset: u16) -> u8 {
        self.read_physical_byte(Self::physical(segment, offset))
    }

    pub fn write_byte(&mut self, segment: u16, offset: u16, value: u8) {
        self.write_physical_byte(Self::physical(segment, offset), value);
    }

    pub fn read_word(&self, segment: u16, offset: u16) -> u16 {
        let low = self.read_byte(segment, offset);
        let high = self.read_byte(segment, offset.wrapping_add(1));
        u16::from_le_bytes([low, high])
    }

    pub fn write_word(&mut self, segment: u16, offset: u16, value: u16) {
        let [low, high] = value.to_le_bytes();
        self.write_byte(segment, offset, low);
        self.write_byte(segment, offset.wrapping_add(1), high);
    }

    /// Translate a segment:offset pair into a 20-bit physical address.
    pub const fn physical(segment: u16, offset: u16) -> u32 {
        (((segment as u32) << 4).wrapping_add(offset as u32)) & ADDRESS_MASK
    }

    /// Load a validated flat image at its segment-relative origin without
    /// recording setup as executed writes. The existing data-only loader remains
    /// in use until instruction fetch is switched to the decoder.
    pub fn load_encoded_image(
        &mut self,
        image: &EncodedProgram,
        segment: u16,
    ) -> Result<(), &'static str> {
        let end = usize::from(image.origin)
            .checked_add(image.bytes.len())
            .ok_or("image exceeds the segment")?;
        if end > 0x1_0000 {
            return Err("image exceeds the segment");
        }
        for (index, byte) in image.bytes.iter().enumerate() {
            let offset = usize::from(image.origin) + index;
            self.write_raw(Self::physical(segment, offset as u16), *byte);
        }
        self.changes.clear();
        Ok(())
    }

    /// Copy declared data into memory without recording it as an execution
    /// change. All other bytes keep their initial zero value.
    pub fn load_program(&mut self, program: &AssembledProgram) {
        let base = program.origin as u32;
        for declaration in &program.data {
            let mut address = base.wrapping_add(declaration.address as u32);
            for value in &declaration.values {
                match value {
                    ResolvedDataValue::Byte(byte) => {
                        self.write_raw(address, *byte);
                        address = address.wrapping_add(1);
                    }
                    ResolvedDataValue::Word(word) => {
                        let [low, high] = word.to_le_bytes();
                        self.write_raw(address, low);
                        self.write_raw(address.wrapping_add(1), high);
                        address = address.wrapping_add(2);
                    }
                    ResolvedDataValue::Bytes(bytes) => {
                        for byte in bytes {
                            self.write_raw(address, *byte);
                            address = address.wrapping_add(1);
                        }
                    }
                    ResolvedDataValue::Uninitialized(count) => {
                        address = address.wrapping_add(*count);
                    }
                }
            }
        }
        // Data loading is program setup, not an executed instruction.
        self.changes.clear();
    }

    fn write_raw(&mut self, address: u32, value: u8) {
        self.bytes[(address & ADDRESS_MASK) as usize] = value;
    }

    /// Undo an instruction's writes without creating new change records.
    pub(crate) fn restore_changes(&mut self, changes: &[MemoryChange]) {
        for change in changes.iter().rev() {
            self.write_raw(change.address, change.before);
        }
        self.changes.clear();
    }

    pub fn clear_changes(&mut self) {
        self.changes.clear();
    }

    pub fn take_changes(&mut self) -> Vec<MemoryChange> {
        std::mem::take(&mut self.changes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_translation_wraps_at_one_megabyte() {
        assert_eq!(Memory::physical(0x0000, 0x0000), 0x00000);
        assert_eq!(Memory::physical(0x1000, 0x0020), 0x10020);
        assert_eq!(Memory::physical(0xFFFF, 0x0020), 0x00010);
    }

    #[test]
    fn words_are_little_endian() {
        let mut memory = Memory::new();
        memory.write_word(0, 0x10, 0x1234);
        assert_eq!(memory.read_physical_byte(0x10), 0x34);
        assert_eq!(memory.read_physical_byte(0x11), 0x12);
        assert_eq!(memory.read_word(0, 0x10), 0x1234);
    }

    #[test]
    fn word_access_wraps_within_the_offset() {
        let mut memory = Memory::new();
        memory.write_word(0, 0xFFFF, 0xABCD);
        assert_eq!(memory.read_physical_byte(0xFFFF), 0xCD);
        assert_eq!(memory.read_physical_byte(0x0000), 0xAB);
    }
}
