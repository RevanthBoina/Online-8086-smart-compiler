//! Two-pass assembler for the supported 8086 subset.
//!
//! # Memory model
//!
//! A program occupies one 64 KiB segment and starts at offset `0000h`. Code and
//! data are laid out in source order with no implicit alignment. A label's value
//! is the current segment offset, so `OFFSET label` and a bare label reference
//! produce the same 16-bit value. Instructions are sized with the same 8086
//! encoding model that `encoder` uses, so the layout here and the bytes emitted
//! there can never disagree; the encoder rejects any instruction whose bytes do
//! not match this layout.
//!
//! # Rejections
//!
//! Unsupported but real instructions use [`codes::UNSUPPORTED_INSTRUCTION`].
//! Misspelled ones use [`codes::UNKNOWN_INSTRUCTION`]. Forms that exist on later
//! processors but not the 8086 (for example `PUSH immediate`) are rejected as
//! unsupported forms.

use crate::diagnostics::{codes, Diagnostic, Span};
use crate::instruction::{
    AssembledData, AssembledInstruction, AssembledProgram, DataDeclaration, DataDirective,
    DataValue, Expr, Instruction, ItemKind, MemoryOperand, Mnemonic, Operand, Register,
    ResolvedDataValue, ResolvedOperand, Size, SourceKind, SourceMapEntry, SourceValue, SymbolInfo,
    SymbolKind,
};
use crate::lexer::tokenize;
use crate::parser::parse;
use crate::symbols::SymbolTable;

pub const ORIGIN: u16 = 0x0000;
const SEGMENT_LIMIT: u32 = 0x1_0000;

#[derive(Debug, Clone)]
pub struct AssemblyResult {
    /// Present only when there are no error diagnostics.
    pub program: Option<AssembledProgram>,
    /// Symbols collected during layout, useful for editor outlines even on error.
    pub symbols: Vec<SymbolInfo>,
    pub diagnostics: Vec<Diagnostic>,
}

impl AssemblyResult {
    pub fn has_errors(&self) -> bool {
        self.diagnostics.iter().any(Diagnostic::is_error)
    }

    pub fn error_count(&self) -> usize {
        self.diagnostics.iter().filter(|d| d.is_error()).count()
    }

    pub fn succeeded(&self) -> bool {
        !self.has_errors() && self.program.is_some()
    }
}

/// Parse and assemble a complete source file.
///
/// ```
/// let result = assembly_engine::assemble("MOV AX, 1234h\nHLT");
/// assert!(result.succeeded());
/// assert_eq!(result.program.unwrap().instructions.len(), 2);
/// ```
pub fn assemble(source: &str) -> AssemblyResult {
    let lexed = tokenize(source);
    let parsed = parse(&lexed.tokens);

    let mut diagnostics = Vec::new();
    diagnostics.extend(lexed.diagnostics);
    diagnostics.extend(parsed.diagnostics);

    let mut layout = Layout::new();
    layout.run(&parsed.program, &mut diagnostics);
    let symbols = layout.symbols.info();

    let mut resolved = Resolver::new(&layout);
    let program = resolved.run(&parsed.program, &layout, &mut diagnostics);

    sort_diagnostics(&mut diagnostics);
    let success = !diagnostics.iter().any(Diagnostic::is_error);
    AssemblyResult {
        program: if success { Some(program) } else { None },
        symbols,
        diagnostics,
    }
}

fn sort_diagnostics(diagnostics: &mut Vec<Diagnostic>) {
    diagnostics.sort_by_key(|diagnostic| (diagnostic.span.offset, diagnostic.code));
    diagnostics.dedup_by(|left, right| {
        left.code == right.code && left.span == right.span && left.message == right.message
    });
}

#[derive(Debug, Clone)]
struct InstructionLayout {
    address: u16,
    size: u32,
    /// The form validated during layout, reused during resolution so the
    /// instruction is validated exactly once.
    form: Option<ValidatedForm>,
}

#[derive(Debug, Clone, Copy)]
struct DataLayout {
    address: u16,
    size: u32,
    valid: bool,
}

struct Layout {
    offset: u32,
    entry: Option<u16>,
    symbols: SymbolTable,
    instructions: Vec<InstructionLayout>,
    data: Vec<DataLayout>,
    source_map: Vec<SourceMapEntry>,
    overflow_reported: bool,
    pending_labels: Vec<String>,
}

impl Layout {
    fn new() -> Self {
        Self {
            offset: 0,
            entry: None,
            symbols: SymbolTable::new(),
            instructions: Vec::new(),
            data: Vec::new(),
            source_map: Vec::new(),
            overflow_reported: false,
            pending_labels: Vec::new(),
        }
    }

    fn run(&mut self, program: &crate::instruction::Program, diagnostics: &mut Vec<Diagnostic>) {
        for item in &program.items {
            match &item.kind {
                ItemKind::Label(name) => self.label(name, item.span, diagnostics),
                ItemKind::Instruction(instruction) => {
                    self.pending_labels.clear();
                    self.instruction(instruction, diagnostics)
                }
                ItemKind::Data(declaration) => {
                    self.data_declaration(declaration, diagnostics);
                    self.pending_labels.clear();
                }
            }
        }
    }

    fn current_address(&self) -> u16 {
        self.offset.min(u16::MAX as u32) as u16
    }

    fn label(&mut self, name: &str, span: Span, diagnostics: &mut Vec<Diagnostic>) {
        let address = self.current_address();
        match self
            .symbols
            .define(name, address, SymbolKind::Label, 0, span)
        {
            Ok(()) => {
                self.pending_labels.push(name.to_string());
                self.source_map.push(SourceMapEntry {
                    address,
                    size: 0,
                    kind: SourceKind::Label,
                    span,
                });
            }
            Err(duplicate) => diagnostics.push(Diagnostic::error(
                codes::DUPLICATE_SYMBOL,
                format!(
                    "symbol '{name}' is already defined at {}:{}",
                    duplicate.existing.span.line, duplicate.existing.span.column
                ),
                span,
            )),
        }
    }

    fn instruction(&mut self, instruction: &Instruction, diagnostics: &mut Vec<Diagnostic>) {
        let address = self.current_address();
        if self.entry.is_none() {
            self.entry = Some(address);
        }

        let (size, form) = match validate_instruction(instruction) {
            Ok(form) => (form.size, Some(form)),
            Err(diagnostic) => {
                diagnostics.push(diagnostic);
                (1, None)
            }
        };

        self.reserve(size, instruction.span, diagnostics);
        self.instructions.push(InstructionLayout {
            address,
            size,
            form,
        });
        self.source_map.push(SourceMapEntry {
            address,
            size,
            kind: SourceKind::Instruction,
            span: instruction.span,
        });
    }

    fn data_declaration(
        &mut self,
        declaration: &DataDeclaration,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let address = self.current_address();
        let (size, valid) = match validate_data(declaration) {
            Ok(size) => (size, true),
            Err(mut errors) => {
                diagnostics.append(&mut errors);
                (1, false)
            }
        };

        for label in &self.pending_labels {
            self.symbols
                .set_kind_and_size(label, SymbolKind::Data, size);
        }

        self.reserve(size, declaration.span, diagnostics);
        self.data.push(DataLayout {
            address,
            size,
            valid,
        });
        self.source_map.push(SourceMapEntry {
            address,
            size,
            kind: SourceKind::Data,
            span: declaration.span,
        });
    }

    fn reserve(&mut self, size: u32, span: Span, diagnostics: &mut Vec<Diagnostic>) {
        if self.offset.saturating_add(size) > SEGMENT_LIMIT && !self.overflow_reported {
            diagnostics.push(Diagnostic::error(
                codes::PROGRAM_TOO_LARGE,
                "program exceeds the 64 KiB segment limit",
                span,
            ));
            self.overflow_reported = true;
        }
        self.offset = self.offset.saturating_add(size).min(SEGMENT_LIMIT);
    }
}

/// Width assigned to each operand after form validation. Immediate widths are
/// the encoded width (1 or 2 bytes), not merely the destination width.
#[derive(Debug, Clone)]
struct ValidatedForm {
    widths: Vec<Size>,
    size: u32,
}

type Check = Result<ValidatedForm, Diagnostic>;

fn fail(code: &'static str, message: impl Into<String>, span: Span) -> Diagnostic {
    Diagnostic::error(code, message, span)
}

fn expect_count(instruction: &Instruction, expected: usize) -> Result<(), Diagnostic> {
    if instruction.operands.len() == expected {
        Ok(())
    } else {
        Err(fail(
            codes::OPERAND_COUNT,
            format!(
                "{} expects {expected} operand{}, found {}",
                instruction.mnemonic.as_str(),
                if expected == 1 { "" } else { "s" },
                instruction.operands.len()
            ),
            instruction.span,
        ))
    }
}

fn is_segment_operand(operand: &Operand) -> Option<Register> {
    match operand {
        Operand::Register(register) if register.is_segment() => Some(*register),
        _ => None,
    }
}

fn validate_instruction(instruction: &Instruction) -> Check {
    let mnemonic = instruction.mnemonic;

    match mnemonic {
        Mnemonic::Nop | Mnemonic::Hlt => {
            expect_count(instruction, 0)?;
            Ok(ValidatedForm {
                widths: vec![],
                size: 1,
            })
        }
        Mnemonic::Ret => validate_ret(instruction),
        Mnemonic::Int => validate_int(instruction),
        Mnemonic::Jmp | Mnemonic::Call => validate_jump(instruction),
        _ if mnemonic.is_short_jump() => validate_conditional_jump(instruction),
        Mnemonic::Push | Mnemonic::Pop => validate_push_pop(instruction),
        Mnemonic::Mov => validate_mov(instruction),
        _ if mnemonic.is_binary_arithmetic() => validate_binary(instruction),
        Mnemonic::Inc | Mnemonic::Dec => validate_inc_dec(instruction),
        Mnemonic::Mul | Mnemonic::Imul | Mnemonic::Div | Mnemonic::Idiv => {
            validate_unary_rm(instruction)
        }
        Mnemonic::Neg | Mnemonic::Not => validate_unary_rm(instruction),
        _ if mnemonic.is_shift() => validate_shift(instruction),
        _ => unreachable!("all supported mnemonics are handled"),
    }
}

fn validate_ret(instruction: &Instruction) -> Check {
    match instruction.operands.as_slice() {
        [] => Ok(ValidatedForm {
            widths: vec![],
            size: 1,
        }),
        [Operand::Immediate(_)] => Ok(ValidatedForm {
            widths: vec![Size::Word],
            size: 3,
        }),
        [operand] => Err(fail(
            codes::OPERAND_TYPE,
            "RET accepts no operand or a 16-bit immediate byte count",
            operand_span(operand, instruction.span),
        )),
        _ => Err(fail(
            codes::OPERAND_COUNT,
            "RET accepts at most one operand",
            instruction.span,
        )),
    }
}

fn validate_int(instruction: &Instruction) -> Check {
    expect_count(instruction, 1)?;
    match &instruction.operands[0] {
        Operand::Immediate(expression) => {
            if expression.symbol.is_some() {
                return Err(fail(
                    codes::OPERAND_TYPE,
                    "INT requires a constant vector number",
                    expression.span,
                ));
            }
            Ok(ValidatedForm {
                widths: vec![Size::Byte],
                size: 2,
            })
        }
        _ => Err(fail(
            codes::OPERAND_TYPE,
            "INT requires an 8-bit immediate vector number",
            operand_span(&instruction.operands[0], instruction.span),
        )),
    }
}

/// True when a jump operand may take the bare numeric form.
///
/// A target such as `JMP -1` would otherwise be stored as the wrapped 16-bit
/// address `FFFFh`, i.e. a jump 65 535 bytes forward from an instruction the
/// author meant to step back. Absolute offsets are therefore unsigned 16-bit
/// values, exactly like `[0FFFFh]`; a symbol or an expression such as
/// `OFFSET label + 2` is still resolved as an address.
fn is_valid_target(expression: &Expr) -> bool {
    expression.symbol.is_some() || (0..=65_535).contains(&expression.addend)
}

/// Shared wording for an out-of-range absolute jump target.
const JUMP_TARGET_MESSAGE: &str =
    "a jump target must be an address between 0 and 65535 (absolute), or use OFFSET label";

fn validate_jump(instruction: &Instruction) -> Check {
    expect_count(instruction, 1)?;
    let operand = &instruction.operands[0];
    match operand {
        Operand::Immediate(expression) => {
            if !is_valid_target(expression) {
                return Err(fail(
                    codes::IMMEDIATE_RANGE,
                    JUMP_TARGET_MESSAGE,
                    expression.span,
                ));
            }
            Ok(ValidatedForm {
                widths: vec![Size::Word],
                size: 3,
            })
        }
        Operand::Register(register) => {
            if !register.is_general_16() {
                Err(fail(
                    codes::OPERAND_SIZE,
                    "indirect JMP requires a 16-bit general register",
                    operand_span(operand, instruction.span),
                ))
            } else {
                Ok(ValidatedForm {
                    widths: vec![Size::Word],
                    size: 2,
                })
            }
        }
        Operand::Memory(memory) => match memory.size {
            None | Some(Size::Word) => Ok(ValidatedForm {
                widths: vec![Size::Word],
                size: 2 + effective_address_bytes(memory),
            }),
            Some(Size::Byte) => Err(fail(
                codes::OPERAND_SIZE,
                "indirect JMP/CALL target must be a word",
                memory.span,
            )),
        },
    }
}

fn validate_conditional_jump(instruction: &Instruction) -> Check {
    expect_count(instruction, 1)?;
    match &instruction.operands[0] {
        Operand::Immediate(expression) => {
            if !is_valid_target(expression) {
                return Err(fail(
                    codes::IMMEDIATE_RANGE,
                    JUMP_TARGET_MESSAGE,
                    expression.span,
                ));
            }
            Ok(ValidatedForm {
                widths: vec![Size::Word],
                size: 2,
            })
        }
        _ => Err(fail(
            codes::OPERAND_TYPE,
            format!(
                "{} requires a label or 16-bit target address",
                instruction.mnemonic.as_str()
            ),
            operand_span(&instruction.operands[0], instruction.span),
        )),
    }
}

fn validate_push_pop(instruction: &Instruction) -> Check {
    expect_count(instruction, 1)?;
    let operand = &instruction.operands[0];
    match operand {
        Operand::Register(register) if register.is_general_16() || register.is_segment() => {
            Ok(ValidatedForm {
                widths: vec![Size::Word],
                size: 1,
            })
        }
        Operand::Register(_) => Err(fail(
            codes::OPERAND_SIZE,
            format!(
                "{} requires a 16-bit or segment register",
                instruction.mnemonic.as_str()
            ),
            operand_span(operand, instruction.span),
        )),
        Operand::Memory(memory) => match memory.size {
            None | Some(Size::Word) => Ok(ValidatedForm {
                widths: vec![Size::Word],
                size: 2 + effective_address_bytes(memory),
            }),
            Some(Size::Byte) => Err(fail(
                codes::OPERAND_SIZE,
                format!(
                    "{} requires a word memory operand",
                    instruction.mnemonic.as_str()
                ),
                memory.span,
            )),
        },
        Operand::Immediate(expression) => Err(fail(
            codes::UNSUPPORTED_FORM,
            "immediate PUSH/POP is not available on the 8086",
            expression.span,
        )),
    }
}

/// Width of a memory operand that must be spelled out with BYTE/WORD PTR.
fn memory_width(memory: &MemoryOperand) -> Result<Size, Diagnostic> {
    memory.size.ok_or_else(|| {
        fail(
            codes::AMBIGUOUS_SIZE,
            "memory operand size is ambiguous; use BYTE PTR or WORD PTR",
            memory.span,
        )
    })
}

/// Resolve the operation width shared by MOV's and the ALU instructions'
/// register/register, register/memory, memory/register and
/// register/immediate forms.
///
/// Both instruction families accept exactly the same operand shapes with the
/// same width rules, so the check lives here once; the two validators only
/// differ in the wording of their errors and in whether a memory destination
/// with an immediate source is legal (it is not for MOV, because that is a
/// store of a constant and each family has its own ambiguities to report).
fn resolve_width(instruction: &Instruction, memory_message: &str) -> Result<Size, Diagnostic> {
    let destination = &instruction.operands[0];
    let source = &instruction.operands[1];
    let mnemonic = instruction.mnemonic.as_str();

    match (destination, source) {
        (Operand::Register(destination), Operand::Register(source)) => {
            if destination.size() != source.size() {
                return Err(fail(
                    codes::OPERAND_SIZE,
                    format!(
                        "register width mismatch: {} is {} and {} is {}",
                        mnemonic,
                        destination.name(),
                        destination.size().name(),
                        source.name(),
                        source.size().name()
                    ),
                    instruction.span,
                ));
            }
            Ok(destination.size())
        }
        (Operand::Register(destination), Operand::Memory(memory)) => {
            if let Some(size) = memory.size {
                if size != destination.size() {
                    return Err(fail(
                        codes::OPERAND_SIZE,
                        format!(
                            "cannot use {} memory with {} register {}",
                            size.name(),
                            destination.size().name(),
                            destination.name()
                        ),
                        memory.span,
                    ));
                }
            }
            Ok(destination.size())
        }
        (Operand::Memory(memory), Operand::Register(source)) => {
            if let Some(size) = memory.size {
                if size != source.size() {
                    return Err(fail(
                        codes::OPERAND_SIZE,
                        format!(
                            "cannot use {} register {} with {} memory",
                            source.size().name(),
                            source.name(),
                            size.name()
                        ),
                        memory.span,
                    ));
                }
            }
            Ok(source.size())
        }
        (Operand::Register(destination), Operand::Immediate(_)) => Ok(destination.size()),
        (Operand::Memory(memory), Operand::Immediate(_)) => memory
            .size
            .ok_or_else(|| fail(codes::AMBIGUOUS_SIZE, memory_message, memory.span)),
        // Rejected (MOV) or impossible after the checks above (ALU).
        (Operand::Immediate(_), _) | (Operand::Memory(_), Operand::Memory(_)) => unreachable!(
            "operand shapes are validated before the width is resolved"
        ),
    }
}

/// Two-operand shapes shared by every instruction family that reads a
/// destination and a source: the destination may not be an immediate, and the
/// two operands may not both be memory. `mnemonic` only affects the wording.
fn reject_two_operand_shapes(instruction: &Instruction, mnemonic: &str) -> Result<(), Diagnostic> {
    let destination = &instruction.operands[0];
    let source = &instruction.operands[1];

    if matches!(destination, Operand::Immediate(_)) {
        return Err(fail(
            codes::OPERAND_TYPE,
            format!("{mnemonic} destination cannot be an immediate"),
            operand_span(destination, instruction.span),
        ));
    }
    if matches!(destination, Operand::Memory(_)) && matches!(source, Operand::Memory(_)) {
        return Err(fail(
            codes::OPERAND_TYPE,
            format!("{mnemonic} cannot use two memory operands"),
            instruction.span,
        ));
    }
    Ok(())
}

fn validate_mov(instruction: &Instruction) -> Check {
    expect_count(instruction, 2)?;
    reject_two_operand_shapes(instruction, "MOV")?;
    let destination = &instruction.operands[0];
    let source = &instruction.operands[1];

    let destination_segment = is_segment_operand(destination);
    let source_segment = is_segment_operand(source);

    // The 8086 has no MOV Sreg, Sreg encoding: 8E /r takes an r/m16 source
    // (general register or memory) and 8C /r takes an r/m16 destination, so a
    // segment register cannot appear in the ModR/M operand at all. `MOV DS, CS`
    // is therefore invalid on real hardware, and the diagnostic points at the
    // two instruction sequences that do work.
    if let (Some(_), Some(_)) = (destination_segment, source_segment) {
        return Err(fail(
            codes::OPERAND_TYPE,
            "the 8086 has no segment-to-segment MOV; use MOV AX, CS / MOV DS, AX or PUSH CS / POP DS",
            instruction.span,
        ));
    }

    if let Some(register) = destination_segment {
        if register == Register::Cs {
            return Err(fail(
                codes::UNSUPPORTED_FORM,
                "CS cannot be loaded with MOV; use a far JMP, CALL or RET",
                operand_span(destination, instruction.span),
            ));
        }
        match source {
            Operand::Register(register) => {
                if !register.is_general_16() {
                    return Err(fail(
                        codes::OPERAND_SIZE,
                        "MOV to a segment register requires a 16-bit register",
                        operand_span(source, instruction.span),
                    ));
                }
            }
            Operand::Memory(memory) => {
                if memory.size == Some(Size::Byte) {
                    return Err(fail(
                        codes::OPERAND_SIZE,
                        "MOV to a segment register requires a word",
                        memory.span,
                    ));
                }
            }
            Operand::Immediate(_) => {
                return Err(fail(
                    codes::OPERAND_TYPE,
                    "MOV cannot load a segment register from an immediate",
                    operand_span(source, instruction.span),
                ))
            }
        }
        return Ok(make_form(instruction, vec![Size::Word, Size::Word]));
    }

    if source_segment.is_some() {
        match destination {
            Operand::Register(register) => {
                if !register.is_general_16() {
                    return Err(fail(
                        codes::OPERAND_SIZE,
                        "MOV from a segment register requires a 16-bit register",
                        operand_span(destination, instruction.span),
                    ));
                }
            }
            Operand::Memory(memory) => {
                if memory.size == Some(Size::Byte) {
                    return Err(fail(
                        codes::OPERAND_SIZE,
                        "MOV from a segment register requires a word",
                        memory.span,
                    ));
                }
            }
            _ => {
                return Err(fail(
                    codes::OPERAND_TYPE,
                    "MOV from a segment register requires a register or memory destination",
                    operand_span(destination, instruction.span),
                ))
            }
        }
        return Ok(make_form(instruction, vec![Size::Word, Size::Word]));
    }

    let width = resolve_width(
        instruction,
        "memory destination size is ambiguous; use BYTE PTR or WORD PTR",
    )?;
    Ok(make_form(instruction, vec![width, width]))
}

fn validate_binary(instruction: &Instruction) -> Check {
    expect_count(instruction, 2)?;
    let mnemonic = instruction.mnemonic.as_str();
    reject_two_operand_shapes(instruction, mnemonic)?;

    let destination = &instruction.operands[0];
    let source = &instruction.operands[1];
    if is_segment_operand(destination).is_some() || is_segment_operand(source).is_some() {
        return Err(fail(
            codes::OPERAND_TYPE,
            format!("segment registers cannot be used with {mnemonic}"),
            instruction.span,
        ));
    }

    // The generic opcode + ModR/M + immediate model always uses an immediate
    // as wide as the operation. The 8086's sign-extended 8-bit form
    // (83 /r ib) for word arithmetic is a separate encoding that this
    // assembler deliberately does not model, so SUB AX, 1 reserves a full
    // word. Byte destinations still use a byte immediate.
    let width = resolve_width(
        instruction,
        "memory operand size is ambiguous; use BYTE PTR or WORD PTR",
    )?;
    Ok(make_form(instruction, vec![width, width]))
}

fn validate_inc_dec(instruction: &Instruction) -> Check {
    expect_count(instruction, 1)?;
    let operand = &instruction.operands[0];
    let width = match operand {
        Operand::Register(register) if register.is_general_16() || register.is_general_8() => {
            register.size()
        }
        Operand::Register(_) => {
            return Err(fail(
                codes::OPERAND_TYPE,
                "INC/DEC do not accept segment registers",
                operand_span(operand, instruction.span),
            ))
        }
        Operand::Memory(memory) => memory_width(memory)?,
        Operand::Immediate(_) => {
            return Err(fail(
                codes::OPERAND_TYPE,
                "INC/DEC require a register or memory operand",
                operand_span(operand, instruction.span),
            ))
        }
    };
    Ok(make_form(instruction, vec![width]))
}

fn validate_unary_rm(instruction: &Instruction) -> Check {
    expect_count(instruction, 1)?;
    let operand = &instruction.operands[0];
    let width = match operand {
        Operand::Register(register) if !register.is_segment() => register.size(),
        Operand::Register(_) => {
            return Err(fail(
                codes::OPERAND_TYPE,
                format!(
                    "{} does not accept a segment register",
                    instruction.mnemonic.as_str()
                ),
                operand_span(operand, instruction.span),
            ))
        }
        Operand::Memory(memory) => memory_width(memory)?,
        Operand::Immediate(_) => {
            return Err(fail(
                codes::OPERAND_TYPE,
                format!(
                    "{} requires a register or memory operand",
                    instruction.mnemonic.as_str()
                ),
                operand_span(operand, instruction.span),
            ))
        }
    };
    Ok(make_form(instruction, vec![width]))
}

fn validate_shift(instruction: &Instruction) -> Check {
    expect_count(instruction, 2)?;
    let destination = &instruction.operands[0];
    let count = &instruction.operands[1];

    let width = match destination {
        Operand::Register(register) if !register.is_segment() => register.size(),
        Operand::Register(_) => {
            return Err(fail(
                codes::OPERAND_TYPE,
                "shift destination cannot be a segment register",
                operand_span(destination, instruction.span),
            ))
        }
        Operand::Memory(memory) => memory_width(memory)?,
        Operand::Immediate(_) => {
            return Err(fail(
                codes::OPERAND_TYPE,
                "shift destination must be a register or memory",
                operand_span(destination, instruction.span),
            ))
        }
    };

    match count {
        Operand::Register(register) if *register == Register::Cl => {}
        Operand::Register(register) => {
            return Err(fail(
                codes::OPERAND_TYPE,
                format!("shift count must be CL, not {}", register.name()),
                operand_span(count, instruction.span),
            ))
        }
        Operand::Immediate(expression) => {
            // Only the literal count 1 has a dedicated 8086 encoding. A
            // symbol that happens to resolve to 1 still has no defined
            // encoding in this model, so it is rejected rather than silently
            // treated as an immediate byte.
            if expression.symbol.is_some() || expression.addend != 1 {
                return Err(fail(
                    codes::UNSUPPORTED_FORM,
                    "the 8086 supports only a shift count of 1 or CL",
                    expression.span,
                ));
            }
        }
        Operand::Memory(_) => {
            return Err(fail(
                codes::OPERAND_TYPE,
                "shift count must be 1 or CL",
                operand_span(count, instruction.span),
            ))
        }
    }

    Ok(make_form(instruction, vec![width, Size::Byte]))
}

fn make_form(instruction: &Instruction, widths: Vec<Size>) -> ValidatedForm {
    let size = instruction_size(instruction, &widths);
    ValidatedForm { widths, size }
}

fn instruction_size(instruction: &Instruction, widths: &[Size]) -> u32 {
    let mnemonic = instruction.mnemonic;
    let operands = &instruction.operands;
    let memory_extra = operands
        .iter()
        .find_map(|operand| match operand {
            Operand::Memory(memory) => Some(effective_address_bytes(memory)),
            _ => None,
        })
        .unwrap_or(0);

    match mnemonic {
        Mnemonic::Nop | Mnemonic::Hlt => 1,
        Mnemonic::Ret => {
            if operands.is_empty() {
                1
            } else {
                3
            }
        }
        Mnemonic::Int => 2,
        _ if mnemonic.is_short_jump() => 2,
        Mnemonic::Jmp | Mnemonic::Call => match operands.first() {
            Some(Operand::Immediate(_)) => 3,
            Some(Operand::Register(_)) => 2,
            Some(Operand::Memory(_)) => 2 + memory_extra,
            _ => 2,
        },
        Mnemonic::Push | Mnemonic::Pop => match operands.first() {
            Some(Operand::Memory(_)) => 2 + memory_extra,
            _ => 1,
        },
        Mnemonic::Inc | Mnemonic::Dec => match operands.first() {
            Some(Operand::Register(register)) if register.is_general_16() => 1,
            Some(Operand::Memory(_)) => 2 + memory_extra,
            _ => 2,
        },
        Mnemonic::Mul
        | Mnemonic::Imul
        | Mnemonic::Div
        | Mnemonic::Idiv
        | Mnemonic::Neg
        | Mnemonic::Not => 2 + memory_extra,
        _ if mnemonic.is_shift() => 2 + memory_extra,
        Mnemonic::Mov => match (operands.first(), operands.get(1)) {
            (Some(Operand::Register(_)), Some(Operand::Immediate(_))) => {
                widths.first().copied().unwrap_or(Size::Word).bytes() + 1
            }
            (Some(Operand::Memory(_)), Some(Operand::Immediate(_))) => {
                2 + memory_extra + widths.get(1).copied().unwrap_or(Size::Word).bytes()
            }
            (Some(Operand::Memory(_)), _) => 2 + memory_extra,
            (_, Some(Operand::Memory(_))) => 2 + memory_extra,
            _ => 2,
        },
        _ if mnemonic.is_binary_arithmetic() => {
            let immediate_extra = operands
                .iter()
                .enumerate()
                .find_map(|(index, operand)| match operand {
                    Operand::Immediate(_) => {
                        Some(widths.get(index).copied().unwrap_or(Size::Word).bytes())
                    }
                    _ => None,
                })
                .unwrap_or(0);
            2 + memory_extra + immediate_extra
        }
        _ => 2,
    }
}

/// Bytes occupied by the ModR/M addressing fields after the opcode.
///
/// Symbolic displacements reserve a full 16-bit displacement so forward
/// references do not change instruction size once symbols become known.
fn effective_address_bytes(memory: &MemoryOperand) -> u32 {
    if memory.is_direct() {
        return 2;
    }
    if memory.displacement.symbol.is_some() {
        return 2;
    }
    if memory.displacement.addend == 0 && memory.base != Some(Register::Bp) {
        return 0;
    }
    if (-128..=127).contains(&memory.displacement.addend) {
        1
    } else {
        2
    }
}

fn operand_span(operand: &Operand, fallback: Span) -> Span {
    match operand {
        Operand::Immediate(expression) => expression.span,
        Operand::Memory(memory) => memory.span,
        Operand::Register(_) => fallback,
    }
}

fn validate_data(declaration: &DataDeclaration) -> Result<u32, Vec<Diagnostic>> {
    let mut errors = Vec::new();
    let mut size = 0u32;
    let unit = declaration.directive.size();

    if declaration.values.is_empty() {
        errors.push(fail(
            codes::EMPTY_DECLARATION,
            format!(
                "{} requires at least one value",
                declaration.directive.as_str()
            ),
            declaration.span,
        ));
    }

    for value in &declaration.values {
        match value {
            DataValue::Integer(number, _) => {
                if !fits_immediate(*number, unit) {
                    errors.push(fail(
                        codes::DATA_RANGE,
                        format!(
                            "value {number} is out of range for {} ({} bits)",
                            declaration.directive.as_str(),
                            unit.bits()
                        ),
                        declaration.span,
                    ));
                }
                size += unit.bytes();
            }
            DataValue::String(bytes) => {
                if declaration.directive != DataDirective::Db {
                    errors.push(fail(
                        codes::INVALID_DATA_VALUE,
                        "strings are only valid with DB",
                        declaration.span,
                    ));
                } else {
                    size += bytes.len() as u32;
                }
            }
            DataValue::Uninitialized => size += unit.bytes(),
            DataValue::Expr(expression) => {
                if expression.offset_of && expression.symbol.is_none() {
                    errors.push(fail(
                        codes::INVALID_DATA_VALUE,
                        "OFFSET requires a symbol",
                        expression.span,
                    ));
                }
                size += unit.bytes();
            }
        }
    }

    if errors.is_empty() {
        Ok(size)
    } else {
        Err(errors)
    }
}

fn fits_immediate(value: i64, size: Size) -> bool {
    match size {
        Size::Byte => (-128..=255).contains(&value),
        Size::Word => (-32768..=65535).contains(&value),
    }
}

struct Resolver<'a> {
    symbols: &'a SymbolTable,
}

impl<'a> Resolver<'a> {
    fn new(layout: &'a Layout) -> Self {
        Self {
            symbols: &layout.symbols,
        }
    }

    fn run(
        &mut self,
        program: &crate::instruction::Program,
        layout: &Layout,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> AssembledProgram {
        let mut instructions = Vec::new();
        let mut data = Vec::new();
        let mut instruction_index = 0;
        let mut data_index = 0;

        for item in &program.items {
            match &item.kind {
                ItemKind::Label(_) => {}
                ItemKind::Instruction(instruction) => {
                    let slot = layout.instructions[instruction_index].clone();
                    instruction_index += 1;
                    if let Some(resolved) =
                        self.resolve_instruction(instruction, slot, diagnostics)
                    {
                        instructions.push(resolved);
                    }
                }
                ItemKind::Data(declaration) => {
                    let slot = layout.data[data_index];
                    data_index += 1;
                    if slot.valid {
                        data.push(self.resolve_data(declaration, slot, diagnostics));
                    }
                }
            }
        }

        AssembledProgram {
            origin: ORIGIN,
            entry: layout.entry.unwrap_or(ORIGIN),
            instructions,
            data,
            source_map: layout.source_map.clone(),
        }
    }

    fn resolve_instruction(
        &mut self,
        instruction: &Instruction,
        slot: InstructionLayout,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> Option<AssembledInstruction> {
        let widths = slot.form.as_ref()?.widths.clone();

        let mut operands = Vec::with_capacity(instruction.operands.len());
        let mut source_values = Vec::new();
        for (index, operand) in instruction.operands.iter().enumerate() {
            let width = widths.get(index).copied().unwrap_or(Size::Word);
            match operand {
                Operand::Register(register) => operands.push(ResolvedOperand::Register(*register)),
                Operand::Immediate(expression) => {
                    let value = self
                        .resolve_expr(expression, diagnostics)
                        .unwrap_or_default();
                    if !fits_immediate(value, width) {
                        diagnostics.push(fail(
                            codes::IMMEDIATE_RANGE,
                            format!(
                                "immediate {value} does not fit in {} ({} bits)",
                                width.name(),
                                width.bits()
                            ),
                            expression.span,
                        ));
                    }
                    source_values.push(SourceValue {
                        span: expression.span,
                        value,
                        size: width,
                        address: expression.offset_of
                            || instruction.mnemonic.is_short_jump()
                            || matches!(instruction.mnemonic, Mnemonic::Jmp | Mnemonic::Call),
                    });
                    operands.push(ResolvedOperand::Immediate {
                        value,
                        size: width,
                        offset_of: expression.offset_of,
                    });
                }
                Operand::Memory(memory) => {
                    let value = self
                        .resolve_expr(&memory.displacement, diagnostics)
                        .unwrap_or_default();
                    let direct = memory.is_direct();
                    let direct_address = if direct {
                        if (0..=65535).contains(&value) {
                            Some(value as u16)
                        } else {
                            diagnostics.push(fail(
                                codes::IMMEDIATE_RANGE,
                                format!("direct address {value} is outside the 16-bit segment"),
                                memory.displacement.span,
                            ));
                            Some(0)
                        }
                    } else {
                        // A displacement is embedded as a 16-bit field, so
                        // the same unsigned range that `[0FFFFh]` accepts
                        // applies to `[BX+0FFFFh]`; two's-complement values
                        // such as -1 remain valid.
                        if !(-32768..=65535).contains(&value) {
                            diagnostics.push(fail(
                                codes::IMMEDIATE_RANGE,
                                format!("displacement {value} does not fit in 16 bits"),
                                memory.displacement.span,
                            ));
                        }
                        None
                    };
                    if memory.displacement.symbol.is_some()
                        || memory.displacement.addend != 0
                        || direct
                    {
                        source_values.push(SourceValue {
                            span: memory.span,
                            value,
                            size: Size::Word,
                            address: direct,
                        });
                    }
                    operands.push(ResolvedOperand::Memory {
                        size: width,
                        base: memory.base,
                        index: memory.index,
                        displacement: value.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
                        direct_address,
                        displacement_bytes: effective_address_bytes(memory) as u8,
                        default_segment: memory.default_segment(),
                    });
                }
            }
        }

        self.check_instruction_ranges(instruction, &slot, &operands, diagnostics);

        Some(AssembledInstruction {
            address: slot.address,
            size: slot.size,
            encoded: Vec::new(),
            mnemonic: instruction.mnemonic,
            text: instruction.text.clone(),
            operands,
            source_values,
            span: instruction.span,
        })
    }

    fn check_instruction_ranges(
        &self,
        instruction: &Instruction,
        slot: &InstructionLayout,
        operands: &[ResolvedOperand],
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        let mnemonic = instruction.mnemonic;

        if mnemonic == Mnemonic::Int {
            if let Some(ResolvedOperand::Immediate { value, .. }) = operands.first() {
                if !(0..=255).contains(value) {
                    diagnostics.push(fail(
                        codes::IMMEDIATE_RANGE,
                        format!("interrupt vector {value} must be between 0 and 255"),
                        instruction.span,
                    ));
                }
            }
        }

        if mnemonic == Mnemonic::Ret {
            if let Some(ResolvedOperand::Immediate { value, .. }) = operands.first() {
                if !(0..=65535).contains(value) {
                    diagnostics.push(fail(
                        codes::IMMEDIATE_RANGE,
                        "RET byte count must be between 0 and 65535",
                        instruction.span,
                    ));
                }
            }
        }

        if mnemonic.is_shift() {
            if let Some(ResolvedOperand::Immediate { value, .. }) = operands.get(1) {
                if *value != 1 {
                    diagnostics.push(fail(
                        codes::UNSUPPORTED_FORM,
                        "the 8086 supports only a shift count of 1 or CL",
                        instruction.span,
                    ));
                }
            }
        }

        // Near JMP/CALL use a 16-bit relative displacement, which wraps within
        // the segment and can therefore reach every offset. Only short
        // conditional jumps and LOOP have a genuinely limited range.
        if mnemonic.is_short_jump() {
            if let Some(ResolvedOperand::Immediate { value, .. }) = operands.first() {
                let target = *value;
                let next = slot.address as i64 + slot.size as i64;
                let raw = (target - next).rem_euclid(65_536);
                let displacement = if raw > 32_767 { raw - 65_536 } else { raw };
                if !(-128..=127).contains(&displacement) {
                    diagnostics.push(fail(
                        codes::JUMP_RANGE,
                        format!(
                            "jump target {target:#06X} is out of range for an 8-bit relative displacement"
                        ),
                        instruction.span,
                    ));
                }
            }
        }
    }

    fn resolve_data(
        &mut self,
        declaration: &DataDeclaration,
        slot: DataLayout,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> AssembledData {
        let mut values = Vec::new();
        let mut source_values = Vec::new();

        for value in &declaration.values {
            match value {
                DataValue::Integer(number, span) => {
                    source_values.push(SourceValue {
                        span: *span,
                        value: *number,
                        size: declaration.directive.size(),
                        address: false,
                    });
                    if declaration.directive == DataDirective::Db {
                        values.push(ResolvedDataValue::Byte(*number as u8));
                    } else {
                        values.push(ResolvedDataValue::Word(*number as u16));
                    }
                }
                DataValue::String(bytes) => {
                    values.push(ResolvedDataValue::Bytes(bytes.clone()));
                }
                DataValue::Uninitialized => {
                    values.push(ResolvedDataValue::Uninitialized(
                        declaration.directive.size().bytes(),
                    ));
                }
                DataValue::Expr(expression) => {
                    let resolved = self.resolve_expr(expression, diagnostics).unwrap_or(0);
                    let size = declaration.directive.size();
                    source_values.push(SourceValue {
                        span: expression.span,
                        value: resolved,
                        size,
                        address: expression.offset_of,
                    });
                    if !fits_immediate(resolved, size) {
                        diagnostics.push(fail(
                            codes::DATA_RANGE,
                            format!(
                                "expression value {resolved} is out of range for {}",
                                declaration.directive.as_str()
                            ),
                            expression.span,
                        ));
                    }
                    if size == Size::Byte {
                        values.push(ResolvedDataValue::Byte(resolved as u8));
                    } else {
                        values.push(ResolvedDataValue::Word(resolved as u16));
                    }
                }
            }
        }

        AssembledData {
            address: slot.address,
            size: slot.size,
            directive: declaration.directive,
            values,
            source_values,
            span: declaration.span,
        }
    }

    fn resolve_expr(&self, expression: &Expr, diagnostics: &mut Vec<Diagnostic>) -> Option<i64> {
        match &expression.symbol {
            Some(name) => match self.symbols.resolve(name) {
                Some(symbol) => match (symbol.address as i64).checked_add(expression.addend) {
                    Some(value) => Some(value),
                    None => {
                        diagnostics.push(fail(
                            codes::IMMEDIATE_RANGE,
                            "symbol offset expression overflows a signed 64-bit value",
                            expression.span,
                        ));
                        None
                    }
                },
                None => {
                    diagnostics.push(fail(
                        codes::UNDEFINED_SYMBOL,
                        format!("undefined symbol '{name}'"),
                        expression.span,
                    ));
                    None
                }
            },
            None => Some(expression.addend),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assemble_ok(source: &str) -> AssembledProgram {
        let result = assemble(source);
        assert!(
            result.succeeded(),
            "expected success, diagnostics: {:#?}",
            result.diagnostics
        );
        result.program.unwrap()
    }

    fn codes_for(source: &str) -> Vec<&'static str> {
        assemble(source)
            .diagnostics
            .into_iter()
            .map(|diagnostic| diagnostic.code)
            .collect()
    }

    #[test]
    fn assembles_mov_register_to_register() {
        let program = assemble_ok("MOV AX, BX");
        assert_eq!(program.instructions.len(), 1);
        assert_eq!(program.instructions[0].address, 0);
        assert_eq!(program.instructions[0].size, 2);
        assert_eq!(program.instructions[0].operands.len(), 2);
    }

    #[test]
    fn places_labels_and_data_in_source_order() {
        let program = assemble_ok("A: DB 1, 2\nB: DW 300h\nMOV AX, OFFSET A\nJMP B");
        assert_eq!(program.data[0].address, 0);
        assert_eq!(program.data[0].size, 2);
        assert_eq!(program.data[1].address, 2);
        assert_eq!(program.data[1].size, 2);
        assert_eq!(program.instructions[0].address, 4);
        assert_eq!(program.instructions[0].size, 3);
        assert_eq!(program.instructions[1].address, 7);
    }

    #[test]
    fn rejects_ambiguous_memory_immediate() {
        assert_eq!(codes_for("MOV [BX], 1"), vec![codes::AMBIGUOUS_SIZE]);
    }

    #[test]
    fn rejects_undefined_symbols() {
        assert_eq!(
            codes_for("MOV AX, OFFSET missing"),
            vec![codes::UNDEFINED_SYMBOL]
        );
    }

    #[test]
    fn empty_source_is_a_valid_empty_program() {
        let program = assemble_ok("");
        assert!(program.instructions.is_empty());
        assert!(program.data.is_empty());
        assert_eq!(program.entry, 0);
    }

    #[test]
    fn comment_only_source_is_valid() {
        let program = assemble_ok("; nothing here\n; still nothing\n");
        assert!(program.instructions.is_empty());
    }

    #[test]
    fn rejects_forward_conditional_jump_out_of_range() {
        let source = format!("JE far\n{}far:\nHLT", "NOP\n".repeat(130));
        let result = assemble(&source);
        assert!(result
            .diagnostics
            .iter()
            .any(|d| d.code == codes::JUMP_RANGE));
    }
}
