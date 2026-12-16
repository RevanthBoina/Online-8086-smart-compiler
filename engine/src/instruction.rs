//! Typed representation of parsed and assembled 8086 instructions.
//!
//! The parser produces `Instruction` values with unresolved expressions. The
//! assembler turns those into `AssembledInstruction` values whose operands have
//! concrete widths and resolved symbols.

use crate::diagnostics::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Size {
    Byte,
    Word,
}

impl Size {
    pub const fn bytes(self) -> u32 {
        match self {
            Self::Byte => 1,
            Self::Word => 2,
        }
    }

    pub const fn bits(self) -> u32 {
        self.bytes() * 8
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Byte => "byte",
            Self::Word => "word",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Register {
    Al,
    Ah,
    Bl,
    Bh,
    Cl,
    Ch,
    Dl,
    Dh,
    Ax,
    Bx,
    Cx,
    Dx,
    Si,
    Di,
    Bp,
    Sp,
    Cs,
    Ds,
    Es,
    Ss,
}

impl Register {
    pub fn from_name(name: &str) -> Option<Self> {
        let upper = name.to_ascii_uppercase();
        Some(match upper.as_str() {
            "AL" => Self::Al,
            "AH" => Self::Ah,
            "BL" => Self::Bl,
            "BH" => Self::Bh,
            "CL" => Self::Cl,
            "CH" => Self::Ch,
            "DL" => Self::Dl,
            "DH" => Self::Dh,
            "AX" => Self::Ax,
            "BX" => Self::Bx,
            "CX" => Self::Cx,
            "DX" => Self::Dx,
            "SI" => Self::Si,
            "DI" => Self::Di,
            "BP" => Self::Bp,
            "SP" => Self::Sp,
            "CS" => Self::Cs,
            "DS" => Self::Ds,
            "ES" => Self::Es,
            "SS" => Self::Ss,
            _ => return None,
        })
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Al => "AL",
            Self::Ah => "AH",
            Self::Bl => "BL",
            Self::Bh => "BH",
            Self::Cl => "CL",
            Self::Ch => "CH",
            Self::Dl => "DL",
            Self::Dh => "DH",
            Self::Ax => "AX",
            Self::Bx => "BX",
            Self::Cx => "CX",
            Self::Dx => "DX",
            Self::Si => "SI",
            Self::Di => "DI",
            Self::Bp => "BP",
            Self::Sp => "SP",
            Self::Cs => "CS",
            Self::Ds => "DS",
            Self::Es => "ES",
            Self::Ss => "SS",
        }
    }

    pub const fn size(self) -> Size {
        match self {
            Self::Al
            | Self::Ah
            | Self::Bl
            | Self::Bh
            | Self::Cl
            | Self::Ch
            | Self::Dl
            | Self::Dh => Size::Byte,
            _ => Size::Word,
        }
    }

    pub const fn is_segment(self) -> bool {
        matches!(self, Self::Cs | Self::Ds | Self::Es | Self::Ss)
    }

    pub const fn is_general_8(self) -> bool {
        matches!(
            self,
            Self::Al | Self::Ah | Self::Bl | Self::Bh | Self::Cl | Self::Ch | Self::Dl | Self::Dh
        )
    }

    pub const fn is_general_16(self) -> bool {
        matches!(
            self,
            Self::Ax | Self::Bx | Self::Cx | Self::Dx | Self::Si | Self::Di | Self::Bp | Self::Sp
        )
    }

    pub const fn is_address_base(self) -> bool {
        matches!(self, Self::Bx | Self::Bp)
    }

    pub const fn is_address_index(self) -> bool {
        matches!(self, Self::Si | Self::Di)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mnemonic {
    Mov,
    Add,
    Adc,
    Sub,
    Sbb,
    Inc,
    Dec,
    Mul,
    Imul,
    Div,
    Idiv,
    Cmp,
    Neg,
    And,
    Or,
    Xor,
    Not,
    Shl,
    Shr,
    Sar,
    Rol,
    Ror,
    Rcl,
    Rcr,
    Jmp,
    Je,
    Jne,
    Ja,
    Jbe,
    Jc,
    Jnc,
    Jg,
    Jge,
    Jl,
    Jle,
    Jp,
    Jnp,
    Jo,
    Jno,
    Js,
    Jns,
    Jcxz,
    Loop,
    Loope,
    Loopne,
    Push,
    Pop,
    Call,
    Ret,
    Iret,
    Pushf,
    Popf,
    Cli,
    Sti,
    Cld,
    Std,
    Nop,
    Hlt,
    Int,
}

impl Mnemonic {
    pub fn from_name(name: &str) -> Option<Self> {
        let upper = name.to_ascii_uppercase();
        Some(match upper.as_str() {
            "MOV" => Self::Mov,
            "ADD" => Self::Add,
            "ADC" => Self::Adc,
            "SUB" => Self::Sub,
            "SBB" => Self::Sbb,
            "INC" => Self::Inc,
            "DEC" => Self::Dec,
            "MUL" => Self::Mul,
            "IMUL" => Self::Imul,
            "DIV" => Self::Div,
            "IDIV" => Self::Idiv,
            "CMP" => Self::Cmp,
            "NEG" => Self::Neg,
            "AND" => Self::And,
            "OR" => Self::Or,
            "XOR" => Self::Xor,
            "NOT" => Self::Not,
            "SHL" | "SAL" => Self::Shl,
            "SHR" => Self::Shr,
            "SAR" => Self::Sar,
            "ROL" => Self::Rol,
            "ROR" => Self::Ror,
            "RCL" => Self::Rcl,
            "RCR" => Self::Rcr,
            "JMP" => Self::Jmp,
            "JE" | "JZ" => Self::Je,
            "JNE" | "JNZ" => Self::Jne,
            "JA" | "JNBE" => Self::Ja,
            "JBE" | "JNA" => Self::Jbe,
            "JB" | "JNAE" | "JC" => Self::Jc,
            "JAE" | "JNB" | "JNC" => Self::Jnc,
            "JG" | "JNLE" => Self::Jg,
            "JGE" | "JNL" => Self::Jge,
            "JL" | "JNGE" => Self::Jl,
            "JLE" | "JNG" => Self::Jle,
            "JP" | "JPE" => Self::Jp,
            "JNP" | "JPO" => Self::Jnp,
            "JO" => Self::Jo,
            "JNO" => Self::Jno,
            "JS" => Self::Js,
            "JNS" => Self::Jns,
            "JCXZ" => Self::Jcxz,
            "LOOP" => Self::Loop,
            "LOOPE" | "LOOPZ" => Self::Loope,
            "LOOPNE" | "LOOPNZ" => Self::Loopne,
            "PUSH" => Self::Push,
            "POP" => Self::Pop,
            "CALL" => Self::Call,
            "RET" => Self::Ret,
            "IRET" => Self::Iret,
            "PUSHF" => Self::Pushf,
            "POPF" => Self::Popf,
            "CLI" => Self::Cli,
            "STI" => Self::Sti,
            "CLD" => Self::Cld,
            "STD" => Self::Std,
            "NOP" => Self::Nop,
            "HLT" => Self::Hlt,
            "INT" => Self::Int,
            _ => return None,
        })
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mov => "MOV",
            Self::Add => "ADD",
            Self::Adc => "ADC",
            Self::Sub => "SUB",
            Self::Sbb => "SBB",
            Self::Inc => "INC",
            Self::Dec => "DEC",
            Self::Mul => "MUL",
            Self::Imul => "IMUL",
            Self::Div => "DIV",
            Self::Idiv => "IDIV",
            Self::Cmp => "CMP",
            Self::Neg => "NEG",
            Self::And => "AND",
            Self::Or => "OR",
            Self::Xor => "XOR",
            Self::Not => "NOT",
            Self::Shl => "SHL",
            Self::Shr => "SHR",
            Self::Sar => "SAR",
            Self::Rol => "ROL",
            Self::Ror => "ROR",
            Self::Rcl => "RCL",
            Self::Rcr => "RCR",
            Self::Jmp => "JMP",
            Self::Je => "JE",
            Self::Jne => "JNE",
            Self::Ja => "JA",
            Self::Jbe => "JBE",
            Self::Jc => "JC",
            Self::Jnc => "JNC",
            Self::Jg => "JG",
            Self::Jge => "JGE",
            Self::Jl => "JL",
            Self::Jle => "JLE",
            Self::Jp => "JP",
            Self::Jnp => "JNP",
            Self::Jo => "JO",
            Self::Jno => "JNO",
            Self::Js => "JS",
            Self::Jns => "JNS",
            Self::Jcxz => "JCXZ",
            Self::Loop => "LOOP",
            Self::Loope => "LOOPE",
            Self::Loopne => "LOOPNE",
            Self::Push => "PUSH",
            Self::Pop => "POP",
            Self::Call => "CALL",
            Self::Ret => "RET",
            Self::Iret => "IRET",
            Self::Pushf => "PUSHF",
            Self::Popf => "POPF",
            Self::Cli => "CLI",
            Self::Sti => "STI",
            Self::Cld => "CLD",
            Self::Std => "STD",
            Self::Nop => "NOP",
            Self::Hlt => "HLT",
            Self::Int => "INT",
        }
    }

    pub const fn is_conditional_jump(self) -> bool {
        matches!(
            self,
            Self::Je
                | Self::Jne
                | Self::Ja
                | Self::Jbe
                | Self::Jc
                | Self::Jnc
                | Self::Jg
                | Self::Jge
                | Self::Jl
                | Self::Jle
                | Self::Jp
                | Self::Jnp
                | Self::Jo
                | Self::Jno
                | Self::Js
                | Self::Jns
        )
    }

    pub const fn is_short_jump(self) -> bool {
        self.is_conditional_jump()
            || matches!(self, Self::Jcxz | Self::Loop | Self::Loope | Self::Loopne)
    }

    pub const fn is_binary_arithmetic(self) -> bool {
        matches!(
            self,
            Self::Add
                | Self::Adc
                | Self::Sub
                | Self::Sbb
                | Self::Cmp
                | Self::And
                | Self::Or
                | Self::Xor
        )
    }

    pub const fn is_shift(self) -> bool {
        matches!(
            self,
            Self::Shl | Self::Shr | Self::Sar | Self::Rol | Self::Ror | Self::Rcl | Self::Rcr
        )
    }
}

/// An unresolved immediate or displacement expression.
///
/// The dialect permits one symbol plus a constant addend. `OFFSET` is recorded
/// for diagnostics and future relocation metadata, but resolves to the same
/// value as a bare symbol (the symbol's address).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr {
    pub symbol: Option<String>,
    pub addend: i64,
    pub offset_of: bool,
    pub span: Span,
}

impl Expr {
    pub fn constant(value: i64, span: Span) -> Self {
        Self {
            symbol: None,
            addend: value,
            offset_of: false,
            span,
        }
    }

    pub fn symbol(name: String, addend: i64, offset_of: bool, span: Span) -> Self {
        Self {
            symbol: Some(name),
            addend,
            offset_of,
            span,
        }
    }

    pub fn is_constant(&self) -> bool {
        self.symbol.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryOperand {
    pub size: Option<Size>,
    pub base: Option<Register>,
    pub index: Option<Register>,
    pub displacement: Expr,
    pub span: Span,
}

impl MemoryOperand {
    pub fn is_direct(&self) -> bool {
        self.base.is_none() && self.index.is_none()
    }

    pub fn default_segment(&self) -> Register {
        if self.base == Some(Register::Bp) {
            Register::Ss
        } else {
            Register::Ds
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operand {
    Register(Register),
    Immediate(Expr),
    Memory(MemoryOperand),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instruction {
    pub mnemonic: Mnemonic,
    /// Original spelling, preserved for diagnostics and editor display.
    pub text: String,
    pub operands: Vec<Operand>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataDirective {
    Db,
    Dw,
}

impl DataDirective {
    pub fn from_name(name: &str) -> Option<Self> {
        match name.to_ascii_uppercase().as_str() {
            "DB" => Some(Self::Db),
            "DW" => Some(Self::Dw),
            _ => None,
        }
    }

    pub const fn size(self) -> Size {
        match self {
            Self::Db => Size::Byte,
            Self::Dw => Size::Word,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Db => "DB",
            Self::Dw => "DW",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataValue {
    Integer(i64, Span),
    String(Vec<u8>),
    Uninitialized,
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDeclaration {
    pub directive: DataDirective,
    pub values: Vec<DataValue>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemKind {
    Label(String),
    Instruction(Instruction),
    Data(DataDeclaration),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub kind: ItemKind,
    pub span: Span,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Program {
    pub items: Vec<Item>,
}

/// Fully resolved operand used by the assembled program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedOperand {
    Register(Register),
    Immediate {
        value: i64,
        size: Size,
        offset_of: bool,
    },
    Memory {
        size: Size,
        base: Option<Register>,
        index: Option<Register>,
        /// Constant part of the effective address. For a direct address this is
        /// the absolute 16-bit offset.
        displacement: i32,
        /// Present only for direct `[disp16]` operands.
        direct_address: Option<u16>,
        /// Number of displacement bytes reserved during layout.
        displacement_bytes: u8,
        default_segment: Register,
    },
}

impl ResolvedOperand {
    pub fn size(&self) -> Size {
        match self {
            Self::Register(register) => register.size(),
            Self::Immediate { size, .. } | Self::Memory { size, .. } => *size,
        }
    }
}

/// A source expression and the value resolved by the assembler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceValue {
    pub span: Span,
    pub value: i64,
    pub size: Size,
    pub address: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssembledInstruction {
    /// Offset within the program segment, not a physical address.
    pub address: u16,
    /// Size in bytes using the documented 8086 encoding model.
    pub size: u32,
    pub mnemonic: Mnemonic,
    pub text: String,
    pub operands: Vec<ResolvedOperand>,
    pub source_values: Vec<SourceValue>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedDataValue {
    Byte(u8),
    Word(u16),
    Bytes(Vec<u8>),
    Uninitialized(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssembledData {
    pub address: u16,
    pub size: u32,
    pub directive: DataDirective,
    pub values: Vec<ResolvedDataValue>,
    pub source_values: Vec<SourceValue>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolKind {
    Label,
    Data,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolInfo {
    pub name: String,
    pub address: u16,
    pub kind: SymbolKind,
    pub size: u32,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Instruction,
    Data,
    Label,
}

/// Maps assembled bytes back to an editor range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceMapEntry {
    pub address: u16,
    pub size: u32,
    pub kind: SourceKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssembledProgram {
    pub origin: u16,
    pub entry: u16,
    pub instructions: Vec<AssembledInstruction>,
    pub data: Vec<AssembledData>,
    pub source_map: Vec<SourceMapEntry>,
}

/// Helpers shared by the parser and assembler for reserve-word names.
pub fn is_reserved_name(name: &str) -> bool {
    Register::from_name(name).is_some()
        || Mnemonic::from_name(name).is_some()
        || DataDirective::from_name(name).is_some()
        || matches!(
            name.to_ascii_uppercase().as_str(),
            "PTR" | "OFFSET" | "BYTE" | "WORD"
        )
}

/// Mnemonics that are recognised as real 8086 instructions but intentionally
/// not implemented in this phase. Reporting these separately from typos keeps
/// compiler diagnostics honest.
pub const KNOWN_UNSUPPORTED_MNEMONICS: &[&str] = &[
    "AAA", "AAD", "AAM", "AAS", "CBW", "CLC", "CMC", "CMPSB", "CMPSW", "CWD", "DAA", "DAS", "ESC",
    "IN", "INT3", "INTO", "LAHF", "LDS", "LEA", "LES", "LODSB", "LODSW", "MOVSB", "MOVSW", "OUT",
    "REP", "REPE", "REPNE", "REPNZ", "REPZ", "RETF", "SAHF", "SCASB", "SCASW", "STC", "STOSB",
    "STOSW", "TEST", "WAIT", "XCHG", "XLAT", "LOCK", "MOVS", "STOS", "LODS", "SCAS", "CMPS", "INS",
    "OUTS", "PUSHA", "POPA", "ENTER", "LEAVE", "BOUND", "ARPL",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_registers_case_insensitively() {
        assert_eq!(Register::from_name("ax"), Some(Register::Ax));
        assert_eq!(Register::from_name("Dh"), Some(Register::Dh));
        assert_eq!(Register::from_name("DS"), Some(Register::Ds));
        assert_eq!(Register::from_name("IP"), None);
    }

    #[test]
    fn unsupported_mnemonic_list_does_not_include_supported_names() {
        for name in KNOWN_UNSUPPORTED_MNEMONICS {
            assert!(
                Mnemonic::from_name(name).is_none(),
                "{name} is both supported and listed as unsupported"
            );
        }
    }

    #[test]
    fn normalises_jump_aliases_but_preserves_text() {
        assert_eq!(Mnemonic::from_name("jz"), Some(Mnemonic::Je));
        assert_eq!(Mnemonic::from_name("JNZ"), Some(Mnemonic::Jne));
        assert_eq!(Mnemonic::from_name("mov"), Some(Mnemonic::Mov));
        assert_eq!(Mnemonic::from_name("lea"), None);
    }
}
