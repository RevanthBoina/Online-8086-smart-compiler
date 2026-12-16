//! 8086 status and control flags and the flag-update rules used by the interpreter.
//!
//! The six arithmetic status flags and three real-mode control flags (TF, IF,
//! DF) are stored as booleans. Status updates are width-aware, so byte
//! operations inspect bit 7 and word operations bit 15.

use crate::instruction::Size;

/// One-bit 8086 status and control flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Flags {
    pub carry: bool,
    pub parity: bool,
    pub auxiliary: bool,
    pub zero: bool,
    pub sign: bool,
    pub overflow: bool,
    pub trap: bool,
    pub interrupt: bool,
    pub direction: bool,
}

impl Flags {
    pub const fn to_word(self) -> u16 {
        let mut word = 0x0002u16;
        if self.carry {
            word |= 0x0001;
        }
        if self.parity {
            word |= 0x0004;
        }
        if self.auxiliary {
            word |= 0x0010;
        }
        if self.zero {
            word |= 0x0040;
        }
        if self.sign {
            word |= 0x0080;
        }
        if self.trap {
            word |= 0x0100;
        }
        if self.interrupt {
            word |= 0x0200;
        }
        if self.direction {
            word |= 0x0400;
        }
        if self.overflow {
            word |= 0x0800;
        }
        word
    }

    pub const fn from_word(word: u16) -> Self {
        Self {
            carry: word & 0x0001 != 0,
            parity: word & 0x0004 != 0,
            auxiliary: word & 0x0010 != 0,
            zero: word & 0x0040 != 0,
            sign: word & 0x0080 != 0,
            trap: word & 0x0100 != 0,
            interrupt: word & 0x0200 != 0,
            direction: word & 0x0400 != 0,
            overflow: word & 0x0800 != 0,
        }
    }

    pub const fn width_mask(width: Size) -> u32 {
        match width {
            Size::Byte => 0x00FF,
            Size::Word => 0xFFFF,
        }
    }

    const fn sign_bit(width: Size) -> u32 {
        match width {
            Size::Byte => 0x0080,
            Size::Word => 0x8000,
        }
    }

    /// True when the low byte of `value` has an even number of set bits.
    pub const fn even_parity(value: u8) -> bool {
        value.count_ones() % 2 == 0
    }

    fn set_zero_sign_parity(&mut self, result: u32, width: Size) {
        let result = result & Self::width_mask(width);
        self.zero = result == 0;
        self.sign = result & Self::sign_bit(width) != 0;
        self.parity = Self::even_parity(result as u8);
    }

    /// Set flags for `lhs + rhs + carry_in`.
    pub fn set_add(&mut self, lhs: u16, rhs: u16, carry_in: bool, width: Size) {
        let mask = Self::width_mask(width);
        let a = u32::from(lhs) & mask;
        let b = u32::from(rhs) & mask;
        let sum = a + b + u32::from(carry_in);
        let result = sum & mask;
        self.carry = sum > mask;
        self.overflow = (a ^ result) & (b ^ result) & Self::sign_bit(width) != 0;
        self.auxiliary = (a ^ b ^ result) & 0x10 != 0;
        self.set_zero_sign_parity(result, width);
    }

    /// Set flags for `lhs - rhs - borrow_in`.
    pub fn set_sub(&mut self, lhs: u16, rhs: u16, borrow_in: bool, width: Size) {
        let mask = Self::width_mask(width);
        let a = u32::from(lhs) & mask;
        let b = u32::from(rhs) & mask;
        let borrow = u32::from(borrow_in);
        let result = a.wrapping_sub(b).wrapping_sub(borrow) & mask;
        self.carry = b + borrow > a;
        self.overflow = (a ^ b) & (a ^ result) & Self::sign_bit(width) != 0;
        self.auxiliary = (a ^ b ^ result) & 0x10 != 0;
        self.set_zero_sign_parity(result, width);
    }

    /// Set flags for a logical AND/OR/XOR.
    ///
    /// Logical operations clear CF and OF. AF has no architecturally defined
    /// result on the 8086; this interpreter deliberately clears it so repeated
    /// runs are deterministic.
    pub fn set_logic(&mut self, result: u16, width: Size) {
        self.carry = false;
        self.overflow = false;
        self.auxiliary = false;
        self.set_zero_sign_parity(u32::from(result), width);
    }

    /// Set flags for INC, preserving the incoming CF as the 8086 requires.
    pub fn set_increment(&mut self, lhs: u16, width: Size) {
        let carry = self.carry;
        self.set_add(lhs, 1, false, width);
        self.carry = carry;
    }

    /// Set flags for DEC, preserving the incoming CF as the 8086 requires.
    pub fn set_decrement(&mut self, lhs: u16, width: Size) {
        let carry = self.carry;
        self.set_sub(lhs, 1, false, width);
        self.carry = carry;
    }

    /// Set flags for NEG (two's-complement negation).
    pub fn set_neg(&mut self, value: u16, width: Size) {
        self.set_sub(0, value, false, width);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parity_is_even_for_the_low_byte() {
        assert!(Flags::even_parity(0x00));
        assert!(Flags::even_parity(0x03));
        assert!(!Flags::even_parity(0x01));
        assert!(Flags::even_parity(0xFF));
    }

    #[test]
    fn addition_sets_carry_overflow_and_zero() {
        let mut flags = Flags::default();
        flags.set_add(0xFFFF, 1, false, Size::Word);
        assert!(flags.carry);
        assert!(flags.zero);
        assert!(!flags.overflow);

        flags.set_add(0x7FFF, 1, false, Size::Word);
        assert!(flags.overflow);
        assert!(!flags.carry);
        assert!(flags.sign);
    }

    #[test]
    fn subtraction_sets_borrow_and_signed_overflow() {
        let mut flags = Flags::default();
        flags.set_sub(0, 1, false, Size::Word);
        assert!(flags.carry);
        assert!(flags.sign);
        assert!(flags.auxiliary);

        flags.set_sub(0x8000, 1, false, Size::Word);
        assert!(flags.overflow);
    }

    #[test]
    fn byte_width_uses_bit_seven() {
        let mut flags = Flags::default();
        flags.set_add(0x7F, 1, false, Size::Byte);
        assert!(flags.overflow);
        assert!(flags.sign);
        assert!(!flags.carry);
    }

    #[test]
    fn logic_clears_carry_overflow_and_auxiliary() {
        let mut flags = Flags {
            carry: true,
            overflow: true,
            auxiliary: true,
            ..Flags::default()
        };
        flags.set_logic(0, Size::Word);
        assert!(!flags.carry);
        assert!(!flags.overflow);
        assert!(!flags.auxiliary);
        assert!(flags.zero);
        assert!(flags.parity);
    }

    #[test]
    fn increment_and_decrement_preserve_carry() {
        let mut flags = Flags {
            carry: true,
            ..Flags::default()
        };
        flags.set_increment(0x7FFF, Size::Word);
        assert!(flags.carry);
        assert!(flags.overflow);

        flags.set_decrement(0x8000, Size::Word);
        assert!(flags.carry);
        assert!(flags.overflow);
    }

    #[test]
    fn converts_flags_to_and_from_16_bit_word() {
        assert_eq!(Flags::default().to_word(), 0x0002);
        let flags = Flags {
            carry: true,
            parity: true,
            auxiliary: true,
            zero: true,
            sign: true,
            overflow: true,
            trap: true,
            interrupt: true,
            direction: true,
        };
        assert_eq!(flags.to_word(), 0x0FD7);
        assert_eq!(Flags::from_word(0xFFFF), flags);
        assert_eq!(Flags::from_word(0xF028), Flags::default());
        assert_eq!(Flags::from_word(0x0000).to_word(), 0x0002);
    }
}
