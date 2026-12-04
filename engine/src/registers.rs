//! The complete 8086 register file used by the instruction interpreter.
//!
//! The general-purpose registers are stored as 16-bit values. Reading or
//! writing `AL`/`AH`, `BL`/`BH`, and so on accesses one byte of the containing
//! word and leaves the sibling byte untouched, matching 8086 behaviour.

use crate::instruction::Register;

/// All 8086 programmer-visible registers except the instruction pointer.
///
/// `IP` is owned by the CPU rather than the register file because instruction
/// fetch is part of the execution loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Registers {
    pub ax: u16,
    pub bx: u16,
    pub cx: u16,
    pub dx: u16,
    pub si: u16,
    pub di: u16,
    pub bp: u16,
    pub sp: u16,
    pub cs: u16,
    pub ds: u16,
    pub es: u16,
    pub ss: u16,
}

impl Registers {
    /// Read a register. Byte registers return their eight-bit value zero
    /// extended, so callers can treat every register value as a `u16`.
    pub const fn read(&self, register: Register) -> u16 {
        match register {
            Register::Al => self.ax & 0x00FF,
            Register::Ah => self.ax >> 8,
            Register::Bl => self.bx & 0x00FF,
            Register::Bh => self.bx >> 8,
            Register::Cl => self.cx & 0x00FF,
            Register::Ch => self.cx >> 8,
            Register::Dl => self.dx & 0x00FF,
            Register::Dh => self.dx >> 8,
            Register::Ax => self.ax,
            Register::Bx => self.bx,
            Register::Cx => self.cx,
            Register::Dx => self.dx,
            Register::Si => self.si,
            Register::Di => self.di,
            Register::Bp => self.bp,
            Register::Sp => self.sp,
            Register::Cs => self.cs,
            Register::Ds => self.ds,
            Register::Es => self.es,
            Register::Ss => self.ss,
        }
    }

    /// Write a register. A byte write updates only the addressed half of the
    /// containing word; a word write replaces the whole word.
    pub fn write(&mut self, register: Register, value: u16) {
        match register {
            Register::Al => self.ax = (self.ax & 0xFF00) | (value & 0x00FF),
            Register::Ah => self.ax = (self.ax & 0x00FF) | ((value & 0x00FF) << 8),
            Register::Bl => self.bx = (self.bx & 0xFF00) | (value & 0x00FF),
            Register::Bh => self.bx = (self.bx & 0x00FF) | ((value & 0x00FF) << 8),
            Register::Cl => self.cx = (self.cx & 0xFF00) | (value & 0x00FF),
            Register::Ch => self.cx = (self.cx & 0x00FF) | ((value & 0x00FF) << 8),
            Register::Dl => self.dx = (self.dx & 0xFF00) | (value & 0x00FF),
            Register::Dh => self.dx = (self.dx & 0x00FF) | ((value & 0x00FF) << 8),
            Register::Ax => self.ax = value,
            Register::Bx => self.bx = value,
            Register::Cx => self.cx = value,
            Register::Dx => self.dx = value,
            Register::Si => self.si = value,
            Register::Di => self.di = value,
            Register::Bp => self.bp = value,
            Register::Sp => self.sp = value,
            Register::Cs => self.cs = value,
            Register::Ds => self.ds = value,
            Register::Es => self.es = value,
            Register::Ss => self.ss = value,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_writes_preserve_the_sibling_byte() {
        let mut registers = Registers::default();
        registers.write(Register::Ax, 0x1234);
        registers.write(Register::Al, 0xAB);
        assert_eq!(registers.ax, 0x12AB);
        registers.write(Register::Ah, 0xCD);
        assert_eq!(registers.ax, 0xCDAB);
        assert_eq!(registers.read(Register::Al), 0x00AB);
        assert_eq!(registers.read(Register::Ah), 0x00CD);
    }

    #[test]
    fn word_registers_round_trip() {
        let words = [
            Register::Ax,
            Register::Bx,
            Register::Cx,
            Register::Dx,
            Register::Si,
            Register::Di,
            Register::Bp,
            Register::Sp,
            Register::Cs,
            Register::Ds,
            Register::Es,
            Register::Ss,
        ];
        let mut registers = Registers::default();
        for (index, register) in words.into_iter().enumerate() {
            registers.write(register, 0x1000 + index as u16);
        }
        for (index, register) in words.into_iter().enumerate() {
            assert_eq!(registers.read(register), 0x1000 + index as u16);
        }
    }
}
