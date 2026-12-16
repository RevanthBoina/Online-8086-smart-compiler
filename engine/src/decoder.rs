//! Decoder for the 8086 instruction forms emitted by the assembler's encoder.
//!
//! This module decodes bytes independently of the assembler's instruction IR.
//! Source locations can be attached by a caller after decoding.
use crate::instruction::{Mnemonic as M, Register as R, ResolvedOperand as O, Size};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    Truncated { offset: usize },
    InvalidOpcode { opcode: u8 },
    InvalidEncoding { opcode: u8, modrm: u8 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedInstruction {
    pub mnemonic: M,
    pub operands: Vec<O>,
    pub length: usize,
}

struct Reader<'a> {
    bytes: &'a [u8],
    position: usize,
    opcode: u8,
}

impl Reader<'_> {
    fn byte(&mut self) -> Result<u8, DecodeError> {
        let value = self
            .bytes
            .get(self.position)
            .copied()
            .ok_or(DecodeError::Truncated {
                offset: self.position,
            })?;
        self.position += 1;
        Ok(value)
    }
    fn word(&mut self) -> Result<u16, DecodeError> {
        let low = self.byte()?;
        let high = self.byte()?;
        Ok(u16::from_le_bytes([low, high]))
    }
    fn immediate(&mut self, size: Size) -> Result<O, DecodeError> {
        let value = match size {
            Size::Byte => i64::from(self.byte()?),
            Size::Word => i64::from(self.word()?),
        };
        Ok(O::Immediate {
            value,
            size,
            offset_of: false,
        })
    }
    fn modrm(&mut self, size: Size) -> Result<(u8, O, u8), DecodeError> {
        let byte = self.byte()?;
        let mode = byte >> 6;
        let field = (byte >> 3) & 7;
        let rm = byte & 7;
        if mode == 3 {
            return Ok((field, O::Register(register(rm, size)), byte));
        }
        let (base, index) = match rm {
            0 => (Some(R::Bx), Some(R::Si)),
            1 => (Some(R::Bx), Some(R::Di)),
            2 => (Some(R::Bp), Some(R::Si)),
            3 => (Some(R::Bp), Some(R::Di)),
            4 => (None, Some(R::Si)),
            5 => (None, Some(R::Di)),
            6 if mode == 0 => (None, None),
            6 => (Some(R::Bp), None),
            _ => (Some(R::Bx), None),
        };
        let direct = mode == 0 && rm == 6;
        let displacement_bytes = if direct || mode == 2 {
            2
        } else if mode == 1 {
            1
        } else {
            0
        };
        let displacement = match displacement_bytes {
            0 => 0,
            1 => i32::from(self.byte()? as i8),
            _ if direct => i32::from(self.word()?),
            _ => i32::from(self.word()? as i16),
        };
        let operand = O::Memory {
            size,
            base,
            index,
            displacement,
            direct_address: if direct {
                Some(displacement as u16)
            } else {
                None
            },
            displacement_bytes,
            default_segment: if base == Some(R::Bp) { R::Ss } else { R::Ds },
        };
        Ok((field, operand, byte))
    }
    fn invalid(&self, modrm: u8) -> DecodeError {
        DecodeError::InvalidEncoding {
            opcode: self.opcode,
            modrm,
        }
    }
}

fn register(number: u8, size: Size) -> R {
    const BYTE: [R; 8] = [R::Al, R::Cl, R::Dl, R::Bl, R::Ah, R::Ch, R::Dh, R::Bh];
    const WORD: [R; 8] = [R::Ax, R::Cx, R::Dx, R::Bx, R::Sp, R::Bp, R::Si, R::Di];
    match size {
        Size::Byte => BYTE[number as usize],
        Size::Word => WORD[number as usize],
    }
}
fn segment(number: u8) -> Option<R> {
    [R::Es, R::Cs, R::Ss, R::Ds].get(number as usize).copied()
}
fn operand(value: i64, size: Size) -> O {
    O::Immediate {
        value,
        size,
        offset_of: false,
    }
}
fn size(word: bool) -> Size {
    if word {
        Size::Word
    } else {
        Size::Byte
    }
}
fn arithmetic(group: u8) -> M {
    [
        M::Add,
        M::Or,
        M::Adc,
        M::Sbb,
        M::And,
        M::Sub,
        M::Xor,
        M::Cmp,
    ][group as usize]
}

/// Decode one instruction at `address`. A short byte slice produces a
/// structured `Truncated` error rather than reading past the supplied bytes.
pub fn decode(bytes: &[u8], address: u16) -> Result<DecodedInstruction, DecodeError> {
    let mut r = Reader {
        bytes,
        position: 0,
        opcode: 0,
    };
    let op = r.byte()?;
    r.opcode = op;
    let (mnemonic, operands) = match op {
        0x90 => (M::Nop, vec![]),
        0xf4 => (M::Hlt, vec![]),
        0xcf => (M::Iret, vec![]),
        0x9c => (M::Pushf, vec![]),
        0x9d => (M::Popf, vec![]),
        0xfa => (M::Cli, vec![]),
        0xfb => (M::Sti, vec![]),
        0xfc => (M::Cld, vec![]),
        0xfd => (M::Std, vec![]),
        0xc3 => (M::Ret, vec![]),
        0xc2 => (M::Ret, vec![r.immediate(Size::Word)?]),
        0xcd => (M::Int, vec![r.immediate(Size::Byte)?]),
        0xe8 | 0xe9 => {
            let rel = r.word()? as i16;
            let target = address
                .wrapping_add(r.position as u16)
                .wrapping_add(rel as u16);
            (
                if op == 0xe8 { M::Call } else { M::Jmp },
                vec![operand(i64::from(target), Size::Word)],
            )
        }
        0x70..=0x7f | 0xe0..=0xe3 => {
            let mnemonic = match op {
                0x70 => M::Jo,
                0x71 => M::Jno,
                0x72 => M::Jc,
                0x73 => M::Jnc,
                0x74 => M::Je,
                0x75 => M::Jne,
                0x76 => M::Jbe,
                0x77 => M::Ja,
                0x78 => M::Js,
                0x79 => M::Jns,
                0x7a => M::Jp,
                0x7b => M::Jnp,
                0x7c => M::Jl,
                0x7d => M::Jge,
                0x7e => M::Jle,
                0x7f => M::Jg,
                0xe0 => M::Loopne,
                0xe1 => M::Loope,
                0xe2 => M::Loop,
                _ => M::Jcxz,
            };
            let rel = r.byte()? as i8;
            let target = address
                .wrapping_add(r.position as u16)
                .wrapping_add(rel as u16);
            (mnemonic, vec![operand(i64::from(target), Size::Word)])
        }
        0x06 | 0x0e | 0x16 | 0x1e | 0x07 | 0x0f | 0x17 | 0x1f => (
            if op & 1 == 0 { M::Push } else { M::Pop },
            vec![O::Register(segment((op >> 3) & 3).unwrap())],
        ),
        0x50..=0x57 => (M::Push, vec![O::Register(register(op & 7, Size::Word))]),
        0x58..=0x5f => (M::Pop, vec![O::Register(register(op & 7, Size::Word))]),
        0x40..=0x47 => (M::Inc, vec![O::Register(register(op & 7, Size::Word))]),
        0x48..=0x4f => (M::Dec, vec![O::Register(register(op & 7, Size::Word))]),
        0xb0..=0xbf => {
            let width = size(op & 8 != 0);
            (
                M::Mov,
                vec![O::Register(register(op & 7, width)), r.immediate(width)?],
            )
        }
        0x88..=0x8b => {
            let width = size(op & 1 != 0);
            let (field, rm, _) = r.modrm(width)?;
            let reg = O::Register(register(field, width));
            (
                M::Mov,
                if op & 2 == 0 {
                    vec![rm, reg]
                } else {
                    vec![reg, rm]
                },
            )
        }
        0x8c | 0x8e => {
            let (field, rm, raw) = r.modrm(Size::Word)?;
            let reg = O::Register(segment(field).ok_or_else(|| r.invalid(raw))?);
            if op == 0x8e && field == 1 {
                return Err(r.invalid(raw));
            }
            (
                M::Mov,
                if op == 0x8c {
                    vec![rm, reg]
                } else {
                    vec![reg, rm]
                },
            )
        }
        0xc6 | 0xc7 => {
            let width = size(op & 1 != 0);
            let (field, rm, raw) = r.modrm(width)?;
            if field != 0 {
                return Err(r.invalid(raw));
            }
            (M::Mov, vec![rm, r.immediate(width)?])
        }
        0x00..=0x03
        | 0x08..=0x0b
        | 0x10..=0x13
        | 0x18..=0x1b
        | 0x20..=0x23
        | 0x28..=0x2b
        | 0x30..=0x33
        | 0x38..=0x3b => {
            let width = size(op & 1 != 0);
            let (field, rm, _) = r.modrm(width)?;
            let reg = O::Register(register(field, width));
            (
                arithmetic(op >> 3),
                if op & 2 == 0 {
                    vec![rm, reg]
                } else {
                    vec![reg, rm]
                },
            )
        }
        0x80 | 0x81 => {
            let width = size(op & 1 != 0);
            let (field, rm, _) = r.modrm(width)?;
            (arithmetic(field), vec![rm, r.immediate(width)?])
        }
        0xfe | 0xff => {
            let width = size(op & 1 != 0);
            let (field, rm, raw) = r.modrm(width)?;
            let m = match field {
                0 => M::Inc,
                1 => M::Dec,
                2 if op == 0xff => M::Call,
                4 if op == 0xff => M::Jmp,
                6 if op == 0xff => M::Push,
                _ => return Err(r.invalid(raw)),
            };
            (m, vec![rm])
        }
        0x8f => {
            let (field, rm, raw) = r.modrm(Size::Word)?;
            if field != 0 {
                return Err(r.invalid(raw));
            }
            (M::Pop, vec![rm])
        }
        0xf6 | 0xf7 => {
            let (field, rm, raw) = r.modrm(size(op & 1 != 0))?;
            let m = match field {
                2 => M::Not,
                3 => M::Neg,
                4 => M::Mul,
                5 => M::Imul,
                6 => M::Div,
                7 => M::Idiv,
                _ => return Err(r.invalid(raw)),
            };
            (m, vec![rm])
        }
        0xd0..=0xd3 => {
            let (field, rm, raw) = r.modrm(size(op & 1 != 0))?;
            let m = match field {
                0 => M::Rol,
                1 => M::Ror,
                2 => M::Rcl,
                3 => M::Rcr,
                4 => M::Shl,
                5 => M::Shr,
                7 => M::Sar,
                _ => return Err(r.invalid(raw)),
            };
            let count = if op & 2 != 0 {
                O::Register(R::Cl)
            } else {
                operand(1, Size::Byte)
            };
            (m, vec![rm, count])
        }
        _ => return Err(DecodeError::InvalidOpcode { opcode: op }),
    };
    Ok(DecodedInstruction {
        mnemonic,
        operands,
        length: r.position,
    })
}
