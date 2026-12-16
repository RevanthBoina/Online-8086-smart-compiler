//! Flat 8086 machine-code encoding of the assembler's resolved IR.
use crate::diagnostics::Span;
use crate::instruction::{
    AssembledInstruction, AssembledProgram, Mnemonic as M, Register as R, ResolvedDataValue as D,
    ResolvedOperand as O, Size, SourceValue,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodingError {
    pub address: u16,
    pub span: Span,
    pub message: String,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    pub kind: &'static str,
    pub offset: usize,
    pub width: u8,
    pub value: i64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedInstruction {
    pub address: u16,
    pub span: Span,
    pub mnemonic: M,
    pub bytes: Vec<u8>,
    pub modrm_offset: Option<usize>,
    pub fields: Vec<Field>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedProgram {
    pub origin: u16,
    pub entry: u16,
    pub bytes: Vec<u8>,
    pub code_size: u32,
    pub data_size: u32,
    pub instructions: Vec<EncodedInstruction>,
    pub source_values: Vec<SourceValue>,
}

fn reg(r: R) -> Option<u8> {
    Some(match r {
        R::Al | R::Ax => 0,
        R::Cl | R::Cx => 1,
        R::Dl | R::Dx => 2,
        R::Bl | R::Bx => 3,
        R::Ah | R::Sp => 4,
        R::Ch | R::Bp => 5,
        R::Dh | R::Si => 6,
        R::Bh | R::Di => 7,
        _ => return None,
    })
}
fn segment(r: R) -> Option<u8> {
    Some(match r {
        R::Es => 0,
        R::Cs => 1,
        R::Ss => 2,
        R::Ds => 3,
        _ => return None,
    })
}
fn word(size: Size) -> u8 {
    if size == Size::Word {
        1
    } else {
        0
    }
}
fn imm(op: &O) -> Option<i64> {
    if let O::Immediate { value, .. } = op {
        Some(*value)
    } else {
        None
    }
}
fn reg_op(op: &O) -> Option<R> {
    if let O::Register(r) = op {
        Some(*r)
    } else {
        None
    }
}
struct Builder {
    bytes: Vec<u8>,
    modrm: Option<usize>,
    fields: Vec<Field>,
}
impl Builder {
    fn new(opcode: u8) -> Self {
        Self {
            bytes: vec![opcode],
            modrm: None,
            fields: vec![],
        }
    }
    fn number(&mut self, kind: &'static str, value: i64, width: u8) {
        let offset = self.bytes.len();
        self.bytes.push(value as u8);
        if width == 16 {
            self.bytes.push((value >> 8) as u8)
        }
        self.fields.push(Field {
            kind,
            offset,
            width,
            value,
        });
    }
    fn rm(&mut self, op: &O, field: u8) -> Result<(), String> {
        self.modrm = Some(self.bytes.len());
        match op {
            O::Register(r) => self
                .bytes
                .push(0xc0 | (field << 3) | reg(*r).ok_or("invalid general register")?),
            O::Memory {
                base,
                index,
                displacement,
                direct_address,
                displacement_bytes,
                ..
            } => {
                let code = match (base, index) {
                    (Some(R::Bx), Some(R::Si)) => 0,
                    (Some(R::Bx), Some(R::Di)) => 1,
                    (Some(R::Bp), Some(R::Si)) => 2,
                    (Some(R::Bp), Some(R::Di)) => 3,
                    (None, Some(R::Si)) => 4,
                    (None, Some(R::Di)) => 5,
                    (Some(R::Bp), None) => 6,
                    (Some(R::Bx), None) => 7,
                    (None, None) => 6,
                    _ => return Err("invalid effective address".into()),
                };
                let mode = if direct_address.is_some() {
                    0
                } else {
                    match displacement_bytes {
                        0 => 0,
                        1 => 1,
                        2 => 2,
                        _ => return Err("invalid displacement width".into()),
                    }
                };
                if code == 6 && mode == 0 && direct_address.is_none() {
                    return Err("[BP] requires a displacement".into());
                }
                self.bytes.push((mode << 6) | (field << 3) | code);
                if *displacement_bytes != 0 {
                    self.number(
                        if direct_address.is_some() {
                            "address"
                        } else {
                            "displacement"
                        },
                        i64::from(*displacement),
                        *displacement_bytes * 8,
                    );
                }
            }
            _ => return Err("expected register or memory".into()),
        }
        Ok(())
    }
}
fn encode_instruction(i: &AssembledInstruction) -> Result<EncodedInstruction, String> {
    let ops = &i.operands;
    let first = || ops.first().ok_or_else(|| "missing operand".to_string());
    let second = || ops.get(1).ok_or_else(|| "missing operand".to_string());
    let b = match i.mnemonic {
        M::Nop => Builder::new(0x90),
        M::Hlt => Builder::new(0xf4),
        M::Iret => Builder::new(0xcf),
        M::Pushf => Builder::new(0x9c),
        M::Popf => Builder::new(0x9d),
        M::Cli => Builder::new(0xfa),
        M::Sti => Builder::new(0xfb),
        M::Cld => Builder::new(0xfc),
        M::Std => Builder::new(0xfd),
        M::Ret => {
            let mut b = Builder::new(if ops.is_empty() { 0xc3 } else { 0xc2 });
            if let Some(op) = ops.first() {
                b.number("immediate", imm(op).ok_or("invalid RET")?, 16)
            }
            b
        }
        M::Int => {
            let mut b = Builder::new(0xcd);
            b.number("immediate", imm(first()?).ok_or("invalid interrupt")?, 8);
            b
        }
        M::Jmp | M::Call => {
            let op = first()?;
            if let Some(target) = imm(op) {
                let mut b = Builder::new(if i.mnemonic == M::Jmp { 0xe9 } else { 0xe8 });
                let d = (target as u16).wrapping_sub(i.address.wrapping_add(i.size as u16));
                b.number("relative", i64::from(d as i16), 16);
                b
            } else {
                let mut b = Builder::new(0xff);
                b.rm(op, if i.mnemonic == M::Call { 2 } else { 4 })?;
                b
            }
        }
        m if m.is_short_jump() => {
            let opcode = match m {
                M::Jo => 0x70,
                M::Jno => 0x71,
                M::Jc => 0x72,
                M::Jnc => 0x73,
                M::Je => 0x74,
                M::Jne => 0x75,
                M::Jbe => 0x76,
                M::Ja => 0x77,
                M::Js => 0x78,
                M::Jns => 0x79,
                M::Jp => 0x7a,
                M::Jnp => 0x7b,
                M::Jl => 0x7c,
                M::Jge => 0x7d,
                M::Jle => 0x7e,
                M::Jg => 0x7f,
                M::Loopne => 0xe0,
                M::Loope => 0xe1,
                M::Loop => 0xe2,
                M::Jcxz => 0xe3,
                _ => unreachable!(),
            };
            let target = imm(first()?).ok_or("invalid branch target")? as u16;
            let displacement = target.wrapping_sub(i.address.wrapping_add(i.size as u16)) as i16;
            if !(-128..=127).contains(&displacement) {
                return Err("short branch displacement is out of range".into());
            }
            let mut b = Builder::new(opcode);
            b.number("relative", i64::from(displacement), 8);
            b
        }
        M::Push | M::Pop => {
            let op = first()?;
            if let Some(r) = reg_op(op) {
                if let Some(n) = segment(r) {
                    Builder::new(if i.mnemonic == M::Push {
                        0x06 + n * 8
                    } else {
                        0x07 + n * 8
                    })
                } else {
                    Builder::new(if i.mnemonic == M::Push {
                        0x50 + reg(r).ok_or("invalid register")?
                    } else {
                        0x58 + reg(r).ok_or("invalid register")?
                    })
                }
            } else {
                let mut b = Builder::new(if i.mnemonic == M::Push { 0xff } else { 0x8f });
                b.rm(op, if i.mnemonic == M::Push { 6 } else { 0 })?;
                b
            }
        }
        M::Inc | M::Dec => {
            let op = first()?;
            if let Some(r) = reg_op(op).filter(|r| r.is_general_16()) {
                Builder::new(
                    (if i.mnemonic == M::Inc { 0x40 } else { 0x48 })
                        + reg(r).ok_or("invalid register")?,
                )
            } else {
                let mut b = Builder::new(0xfe + word(op.size()));
                b.rm(op, if i.mnemonic == M::Inc { 0 } else { 1 })?;
                b
            }
        }
        M::Not | M::Neg | M::Mul | M::Imul | M::Div | M::Idiv => {
            let op = first()?;
            let ext = match i.mnemonic {
                M::Not => 2,
                M::Neg => 3,
                M::Mul => 4,
                M::Imul => 5,
                M::Div => 6,
                M::Idiv => 7,
                _ => unreachable!(),
            };
            let mut b = Builder::new(0xf6 + word(op.size()));
            b.rm(op, ext)?;
            b
        }
        m if m.is_shift() => {
            let op = first()?;
            let count = second()?;
            let ext = match m {
                M::Rol => 0,
                M::Ror => 1,
                M::Rcl => 2,
                M::Rcr => 3,
                M::Shl => 4,
                M::Shr => 5,
                M::Sar => 7,
                _ => unreachable!(),
            };
            let mut b = Builder::new(
                0xd0 + word(op.size())
                    + if matches!(count, O::Register(R::Cl)) {
                        2
                    } else {
                        0
                    },
            );
            b.rm(op, ext)?;
            b
        }
        M::Mov => {
            let dst = first()?;
            let src = second()?;
            if let Some(value) = imm(src) {
                if let Some(r) = reg_op(dst) {
                    let mut b = Builder::new(
                        0xb0 + word(dst.size()) * 8 + reg(r).ok_or("invalid MOV register")?,
                    );
                    b.number("immediate", value, dst.size().bits() as u8);
                    b
                } else {
                    let mut b = Builder::new(0xc6 + word(dst.size()));
                    b.rm(dst, 0)?;
                    b.number("immediate", value, dst.size().bits() as u8);
                    b
                }
            } else if let Some(s) = reg_op(dst).and_then(segment) {
                if s == 1 {
                    return Err("cannot encode write to CS".into());
                }
                let mut b = Builder::new(0x8e);
                b.rm(src, s)?;
                b
            } else if let Some(s) = reg_op(src).and_then(segment) {
                let mut b = Builder::new(0x8c);
                b.rm(dst, s)?;
                b
            } else if let Some(r) = reg_op(src) {
                let mut b = Builder::new(0x88 + word(dst.size()));
                b.rm(dst, reg(r).ok_or("invalid register")?)?;
                b
            } else {
                let r = reg_op(dst).and_then(reg).ok_or("invalid destination")?;
                let mut b = Builder::new(0x8a + word(dst.size()));
                b.rm(src, r)?;
                b
            }
        }
        m if m.is_binary_arithmetic() => {
            let dst = first()?;
            let src = second()?;
            let group = match m {
                M::Add => 0,
                M::Or => 1,
                M::Adc => 2,
                M::Sbb => 3,
                M::And => 4,
                M::Sub => 5,
                M::Xor => 6,
                M::Cmp => 7,
                _ => unreachable!(),
            };
            if let Some(value) = imm(src) {
                let mut b = Builder::new(0x80 + word(dst.size()));
                b.rm(dst, group)?;
                b.number("immediate", value, dst.size().bits() as u8);
                b
            } else if let Some(r) = reg_op(src) {
                let mut b = Builder::new(group * 8 + word(dst.size()));
                b.rm(dst, reg(r).ok_or("invalid register")?)?;
                b
            } else {
                let r = reg_op(dst).and_then(reg).ok_or("invalid destination")?;
                let mut b = Builder::new(group * 8 + 2 + word(dst.size()));
                b.rm(src, r)?;
                b
            }
        }
        _ => return Err("unsupported instruction".into()),
    };
    if b.bytes.len() != i.size as usize {
        return Err(format!(
            "encoded {} bytes but layout reserved {}",
            b.bytes.len(),
            i.size
        ));
    }
    Ok(EncodedInstruction {
        address: i.address,
        span: i.span,
        mnemonic: i.mnemonic,
        bytes: b.bytes,
        modrm_offset: b.modrm,
        fields: b.fields,
    })
}

pub fn encode(program: &AssembledProgram) -> Result<EncodedProgram, EncodingError> {
    let mut image = vec![0u8; 65536];
    let mut occupied = vec![false; 65536];
    let mut size = usize::from(program.origin);
    let mut code_size = 0;
    let mut data_size = 0;
    let mut instructions = Vec::new();
    let mut put = |address: u16, bytes: &[u8], span: Span| -> Result<(), EncodingError> {
        let start = usize::from(address);
        let end = start
            .checked_add(bytes.len())
            .ok_or_else(|| EncodingError {
                address,
                span,
                message: "range overflow".into(),
            })?;
        if start < usize::from(program.origin) || end > 65536 {
            return Err(EncodingError {
                address,
                span,
                message: "range outside program segment".into(),
            });
        }
        if occupied[start..end].iter().any(|v| *v) {
            return Err(EncodingError {
                address,
                span,
                message: "overlapping output ranges".into(),
            });
        }
        image[start..end].copy_from_slice(bytes);
        occupied[start..end].fill(true);
        size = size.max(end);
        Ok(())
    };
    for i in &program.instructions {
        let encoded = encode_instruction(i).map_err(|message| EncodingError {
            address: i.address,
            span: i.span,
            message,
        })?;
        put(i.address, &encoded.bytes, i.span)?;
        code_size += i.size;
        instructions.push(encoded);
    }
    for d in &program.data {
        let mut bytes = Vec::new();
        for value in &d.values {
            match value {
                D::Byte(n) => bytes.push(*n),
                D::Word(n) => bytes.extend_from_slice(&n.to_le_bytes()),
                D::Bytes(b) => bytes.extend_from_slice(b),
                D::Uninitialized(n) => bytes.resize(bytes.len() + *n as usize, 0),
            }
        }
        if bytes.len() != d.size as usize {
            return Err(EncodingError {
                address: d.address,
                span: d.span,
                message: "data size differs from layout".into(),
            });
        }
        put(d.address, &bytes, d.span)?;
        data_size += d.size;
    }
    Ok(EncodedProgram {
        origin: program.origin,
        entry: program.entry,
        bytes: image[usize::from(program.origin)..size].to_vec(),
        code_size,
        data_size,
        instructions,
        source_values: program
            .instructions
            .iter()
            .flat_map(|i| i.source_values.iter())
            .chain(program.data.iter().flat_map(|d| d.source_values.iter()))
            .cloned()
            .collect(),
    })
}
