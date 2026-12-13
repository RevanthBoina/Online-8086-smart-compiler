//! Recursive-descent parser for supported 8086 assembly.
//!
//! Errors are recovered at line boundaries so one typo does not hide the rest
//! of the program. Unsupported instructions are distinguished from unknown
//! mnemonics and unsupported directives.

use crate::diagnostics::{codes, Diagnostic, Span};
use crate::instruction::{
    DataDeclaration, DataDirective, DataValue, Expr, Instruction, Item, ItemKind, MemoryOperand,
    Mnemonic, Operand, Program, Register, Size, KNOWN_UNSUPPORTED_MNEMONICS,
};
use crate::lexer::{Token, TokenKind};

#[derive(Debug, Clone, Default)]
pub struct ParseResult {
    pub program: Program,
    pub diagnostics: Vec<Diagnostic>,
}

pub fn parse(tokens: &[Token]) -> ParseResult {
    let mut parser = Parser {
        tokens,
        position: 0,
        diagnostics: Vec::new(),
        items: Vec::new(),
    };
    parser.run();
    ParseResult {
        program: Program {
            items: parser.items,
        },
        diagnostics: parser.diagnostics,
    }
}

struct Parser<'a> {
    tokens: &'a [Token],
    position: usize,
    diagnostics: Vec<Diagnostic>,
    items: Vec<Item>,
}

impl Parser<'_> {
    fn run(&mut self) {
        while !self.at_eof() {
            if matches!(self.current_kind(), TokenKind::Newline) {
                self.advance();
                continue;
            }
            self.parse_line();
        }
    }

    fn parse_line(&mut self) {
        while let (TokenKind::Identifier(name), Some(TokenKind::Colon)) =
            (self.current_kind(), self.peek_kind(1))
        {
            let name = name.clone();
            let span = self
                .current()
                .span
                .merge(self.tokens[self.position + 1].span);
            self.position += 2;

            if crate::instruction::is_reserved_name(&name) {
                self.diagnostics.push(Diagnostic::error(
                    codes::RESERVED_SYMBOL,
                    format!("'{name}' is a reserved register or instruction name"),
                    span,
                ));
            } else {
                self.items.push(Item {
                    kind: ItemKind::Label(name),
                    span,
                });
            }

            if self.at_line_end() {
                break;
            }
        }

        if self.at_line_end() {
            self.consume_line_end();
            return;
        }

        let first = self.current().clone();
        let TokenKind::Identifier(word) = &first.kind else {
            self.diagnostics.push(Diagnostic::error(
                codes::EXPECTED_INSTRUCTION,
                format!("expected an instruction, found {}", first.kind.describe()),
                first.span,
            ));
            self.skip_line();
            return;
        };

        // `count DB 10` is a label without its colon. Recovery keeps going: the
        // label is defined and the statement after it is parsed, so the rest of
        // the program (and the rest of its diagnostics) is still checked.
        if Mnemonic::from_name(word).is_none()
            && DataDirective::from_name(word).is_none()
            && !is_unsupported_directive(word)
        {
            if self.following_statement_supports_label() {
                self.diagnostics.push(Diagnostic::error(
                    codes::INVALID_LABEL,
                    format!("expected ':' after label '{word}'"),
                    first.span,
                ));
                if !crate::instruction::is_reserved_name(word) {
                    self.items.push(Item {
                        kind: ItemKind::Label(word.clone()),
                        span: first.span,
                    });
                }
                self.advance();
                self.parse_line();
                return;
            }
        }

        let recovered = if DataDirective::from_name(word).is_some() {
            self.parse_data(word.clone(), first.span)
        } else if is_unsupported_directive(word) {
            self.diagnostics.push(Diagnostic::error(
                codes::UNSUPPORTED_DIRECTIVE,
                format!("directive '{word}' is not supported"),
                first.span,
            ));
            self.skip_line();
            true
        } else {
            self.parse_instruction(word.clone(), first.span)
        };

        if !recovered && !self.at_line_end() {
            self.diagnostics.push(Diagnostic::error(
                codes::TRAILING_TOKENS,
                format!(
                    "unexpected {} after statement; use one statement per line",
                    self.current_kind().describe()
                ),
                self.current().span,
            ));
            self.skip_line();
        }
    }

    /// True when the identifier after the current one starts a statement that
    /// can carry a label, i.e. the current identifier is a colon-less label.
    fn following_statement_supports_label(&self) -> bool {
        matches!(self.peek_kind(1), Some(TokenKind::Identifier(next))
            if Mnemonic::from_name(next).is_some()
                || DataDirective::from_name(next).is_some()
                || is_unsupported_directive(next))
    }

    fn parse_instruction(&mut self, word: String, span: Span) -> bool {
        let Some(mnemonic) = Mnemonic::from_name(&word) else {
            let upper = word.to_ascii_uppercase();
            let (code, message) = if KNOWN_UNSUPPORTED_MNEMONICS.contains(&upper.as_str()) {
                (
                    codes::UNSUPPORTED_INSTRUCTION,
                    format!("instruction '{upper}' is not supported yet"),
                )
            } else {
                (
                    codes::UNKNOWN_INSTRUCTION,
                    format!("unknown instruction '{word}'"),
                )
            };
            self.diagnostics
                .push(Diagnostic::error(code, message, span));
            self.skip_line();
            return true;
        };

        self.advance(); // mnemonic
        let mut operands = Vec::new();

        if !self.at_line_end() {
            loop {
                let diagnostics_before = self.diagnostics.len();
                match self.parse_operand() {
                    Some(operand) => operands.push(operand),
                    None => {
                        if self.diagnostics.len() == diagnostics_before {
                            self.diagnostics.push(Diagnostic::error(
                                codes::EXPECTED_OPERAND,
                                format!(
                                    "expected an operand, found {}",
                                    self.current_kind().describe()
                                ),
                                self.current().span,
                            ));
                        }
                        self.skip_line();
                        return true;
                    }
                }

                if matches!(self.current_kind(), TokenKind::Comma) {
                    self.advance();
                    if self.at_line_end() {
                        self.diagnostics.push(Diagnostic::error(
                            codes::EXPECTED_OPERAND,
                            "expected an operand after ','",
                            self.tokens[self.position.saturating_sub(1)].span,
                        ));
                        self.skip_line();
                        return true;
                    }
                    continue;
                }
                break;
            }
        }

        let end = self.tokens[self.position.saturating_sub(1)].span;
        let instruction_span = span.merge(end);
        self.items.push(Item {
            kind: ItemKind::Instruction(Instruction {
                mnemonic,
                text: word,
                operands,
                span: instruction_span,
            }),
            span: instruction_span,
        });
        false
    }

    fn parse_data(&mut self, word: String, span: Span) -> bool {
        let directive = DataDirective::from_name(&word).expect("checked by caller");
        self.advance();
        let mut values = Vec::new();

        if self.at_line_end() {
            self.diagnostics.push(Diagnostic::error(
                codes::EMPTY_DECLARATION,
                format!("{word} requires at least one value"),
                span,
            ));
            self.consume_line_end();
            return true;
        }

        loop {
            let value_start = self.current().span;
            let sign = if matches!(self.current_kind(), TokenKind::Minus) {
                self.advance();
                -1
            } else {
                if matches!(self.current_kind(), TokenKind::Plus) {
                    self.advance();
                }
                1
            };

            let value = match self.current_kind().clone() {
                TokenKind::Number(number) => {
                    let number_span = self.current().span;
                    self.advance();
                    Some(DataValue::Integer(
                        sign * number,
                        value_start.merge(number_span),
                    ))
                }
                TokenKind::Question => {
                    if sign < 0 {
                        self.diagnostics.push(Diagnostic::error(
                            codes::INVALID_DATA_VALUE,
                            "'?' cannot have a sign",
                            value_start,
                        ));
                    }
                    self.advance();
                    Some(DataValue::Uninitialized)
                }
                TokenKind::Str(bytes) => {
                    if sign < 0 {
                        self.diagnostics.push(Diagnostic::error(
                            codes::INVALID_DATA_VALUE,
                            "strings cannot have a sign",
                            value_start,
                        ));
                    }
                    self.advance();
                    if directive == DataDirective::Dw {
                        self.diagnostics.push(Diagnostic::error(
                            codes::INVALID_DATA_VALUE,
                            "strings are only valid with DB",
                            value_start,
                        ));
                    }
                    if bytes.is_empty() {
                        self.diagnostics.push(Diagnostic::error(
                            codes::INVALID_DATA_VALUE,
                            "empty strings are not supported",
                            value_start,
                        ));
                    }
                    Some(DataValue::String(bytes))
                }
                TokenKind::Identifier(name) => {
                    if Register::from_name(&name).is_some()
                        || is_unsupported_register(&name.to_ascii_uppercase())
                    {
                        self.diagnostics.push(Diagnostic::error(
                            codes::INVALID_DATA_VALUE,
                            format!("register '{name}' cannot be used as a data value"),
                            value_start,
                        ));
                        self.skip_line();
                        return true;
                    }
                    if sign < 0 {
                        self.diagnostics.push(Diagnostic::error(
                            codes::INVALID_DATA_VALUE,
                            "symbols cannot be negated in a data declaration",
                            value_start,
                        ));
                    }
                    match self.parse_expr(true) {
                        Some(expression) => Some(DataValue::Expr(expression)),
                        None => {
                            self.diagnostics.push(Diagnostic::error(
                                codes::INVALID_DATA_VALUE,
                                "expected a symbol in data declaration",
                                value_start,
                            ));
                            self.skip_line();
                            return true;
                        }
                    }
                }
                _ => None,
            };

            let Some(value) = value else {
                self.diagnostics.push(Diagnostic::error(
                    codes::INVALID_DATA_VALUE,
                    format!(
                        "expected a data value, found {}",
                        self.current_kind().describe()
                    ),
                    self.current().span,
                ));
                self.skip_line();
                return true;
            };
            values.push(value);

            if matches!(self.current_kind(), TokenKind::Comma) {
                self.advance();
                if self.at_line_end() {
                    self.diagnostics.push(Diagnostic::error(
                        codes::EMPTY_DECLARATION,
                        "expected a value after ','",
                        self.tokens[self.position.saturating_sub(1)].span,
                    ));
                    self.skip_line();
                    return true;
                }
                continue;
            }
            break;
        }

        let end = self.tokens[self.position.saturating_sub(1)].span;
        let declaration_span = span.merge(end);
        self.items.push(Item {
            kind: ItemKind::Data(DataDeclaration {
                directive,
                values,
                span: declaration_span,
            }),
            span: declaration_span,
        });
        false
    }

    fn parse_operand(&mut self) -> Option<Operand> {
        match self.current_kind().clone() {
            TokenKind::LBracket => self.parse_memory(None).map(Operand::Memory),
            TokenKind::Identifier(name) => {
                if let Some(register) = Register::from_name(&name) {
                    if register.is_segment() && matches!(self.peek_kind(1), Some(TokenKind::Colon))
                    {
                        return self.parse_segment_override(None);
                    }
                    self.advance();
                    return Some(Operand::Register(register));
                }

                let upper = name.to_ascii_uppercase();
                if is_unsupported_register(&upper) {
                    let span = self.current().span;
                    self.advance();
                    self.diagnostics.push(Diagnostic::error(
                        codes::UNSUPPORTED_FORM,
                        if upper == "IP" {
                            "IP cannot be used as an instruction operand".to_string()
                        } else {
                            format!("{upper} is not available on the 8086")
                        },
                        span,
                    ));
                    return None;
                }
                let followed_by_operand = !matches!(
                    self.peek_kind(1),
                    None | Some(TokenKind::Newline) | Some(TokenKind::Eof) | Some(TokenKind::Comma)
                );
                if followed_by_operand
                    && matches!(
                        upper.as_str(),
                        "DWORD" | "QWORD" | "TBYTE" | "SHORT" | "NEAR" | "FAR"
                    )
                {
                    let qualifier_span = self.current().span;
                    self.advance();
                    if matches!(self.current_kind(), TokenKind::Identifier(ptr) if ptr.eq_ignore_ascii_case("PTR"))
                    {
                        self.advance();
                    }
                    let message = if matches!(upper.as_str(), "DWORD" | "QWORD" | "TBYTE") {
                        format!("{upper} PTR is not supported; use BYTE PTR or WORD PTR")
                    } else {
                        format!("{upper} operand qualifiers are not supported")
                    };
                    self.diagnostics.push(Diagnostic::error(
                        codes::UNSUPPORTED_FORM,
                        message,
                        qualifier_span,
                    ));
                    return self.parse_operand();
                }
                if matches!(upper.as_str(), "BYTE" | "WORD") {
                    let size = if upper == "BYTE" {
                        Size::Byte
                    } else {
                        Size::Word
                    };
                    let qualifier_span = self.current().span;
                    self.advance();
                    if !matches!(self.current_kind(), TokenKind::Identifier(ptr) if ptr.eq_ignore_ascii_case("PTR"))
                    {
                        self.diagnostics.push(Diagnostic::error(
                            codes::EXPECTED_PTR,
                            format!("expected PTR after {upper}"),
                            qualifier_span.merge(self.current().span),
                        ));
                        return None;
                    }
                    self.advance();
                    if matches!(self.current_kind(), TokenKind::LBracket) {
                        return self.parse_memory(Some(size)).map(Operand::Memory);
                    }
                    if let TokenKind::Identifier(register_name) = self.current_kind() {
                        if let Some(register) = Register::from_name(register_name) {
                            if register.is_segment()
                                && matches!(self.peek_kind(1), Some(TokenKind::Colon))
                            {
                                return self.parse_segment_override(Some(size));
                            }
                            self.diagnostics.push(Diagnostic::error(
                                codes::OPERAND_TYPE,
                                "a size qualifier requires a memory operand",
                                self.current().span,
                            ));
                            return None;
                        }
                    }
                    let expression = self.parse_expr(false)?;
                    let span = qualifier_span.merge(expression.span);
                    return Some(Operand::Memory(MemoryOperand {
                        size: Some(size),
                        base: None,
                        index: None,
                        displacement: expression,
                        newline_in_brackets: false,
                        segment_override: false,
                        span,
                    }));
                }

                self.parse_expr(true).map(Operand::Immediate)
            }
            TokenKind::Number(_) | TokenKind::Minus | TokenKind::Plus => {
                self.parse_expr(false).map(Operand::Immediate)
            }
            _ => None,
        }
    }

    /// Parse an immediate expression, optionally accepting `OFFSET symbol`.
    fn parse_expr(&mut self, allow_offset: bool) -> Option<Expr> {
        let start = self.current().span;
        let mut sign = 1_i64;
        if matches!(self.current_kind(), TokenKind::Minus) {
            self.advance();
            sign = -1;
        } else if matches!(self.current_kind(), TokenKind::Plus) {
            self.advance();
        }

        if allow_offset
            && matches!(self.current_kind(), TokenKind::Identifier(word) if word.eq_ignore_ascii_case("OFFSET"))
        {
            if sign < 0 {
                self.diagnostics.push(Diagnostic::error(
                    codes::OPERAND_TYPE,
                    "OFFSET expressions cannot be negated",
                    start,
                ));
            }
            self.advance();
            let TokenKind::Identifier(name) = self.current_kind().clone() else {
                self.diagnostics.push(Diagnostic::error(
                    codes::EXPECTED_OPERAND,
                    "OFFSET requires a symbol name",
                    self.current().span,
                ));
                return None;
            };
            if Register::from_name(&name).is_some() {
                self.diagnostics.push(Diagnostic::error(
                    codes::OPERAND_TYPE,
                    "OFFSET cannot be applied to a register",
                    self.current().span,
                ));
                return None;
            }
            let name_span = self.current().span;
            self.advance();
            let addend = self.parse_optional_addend();
            let span = start.merge(addend.1.unwrap_or(name_span));
            return Some(Expr::symbol(name, addend.0, true, span));
        }

        match self.current_kind().clone() {
            TokenKind::Number(value) => {
                self.advance();
                Some(Expr::constant(sign * value, start))
            }
            TokenKind::Identifier(name) => {
                if Register::from_name(&name).is_some() {
                    return None;
                }
                if sign < 0 {
                    self.diagnostics.push(Diagnostic::error(
                        codes::OPERAND_TYPE,
                        "symbols cannot be negated",
                        start,
                    ));
                }
                self.advance();
                let addend = self.parse_optional_addend();
                let span = start.merge(addend.1.unwrap_or(self.tokens[self.position - 1].span));
                Some(Expr::symbol(name, addend.0, false, span))
            }
            _ => None,
        }
    }

    /// Optional `+ constant` / `- constant` after a symbol.
    fn parse_optional_addend(&mut self) -> (i64, Option<Span>) {
        let sign = match self.current_kind() {
            TokenKind::Plus => 1,
            TokenKind::Minus => -1,
            _ => return (0, None),
        };
        let sign_span = self.current().span;
        let saved = self.position;
        self.advance();
        if let TokenKind::Number(value) = self.current_kind().clone() {
            self.advance();
            (
                sign * value,
                Some(sign_span.merge(self.tokens[self.position - 1].span)),
            )
        } else {
            // A following `-`/`+` may belong to the next memory term.
            self.position = saved;
            self.diagnostics.push(Diagnostic::error(
                codes::EXPECTED_OPERAND,
                "expected a constant after the sign",
                self.current().span,
            ));
            (0, None)
        }
    }

    fn parse_memory(&mut self, size: Option<Size>) -> Option<MemoryOperand> {
        let open = self.current().span;
        self.advance(); // '['
        let mut registers: Vec<(Register, Span)> = Vec::new();
        let mut symbol: Option<(String, Span)> = None;
        let mut addend = 0_i64;
        let mut first_term = true;
        let mut newline_in_brackets = false;

        while !matches!(
            self.current_kind(),
            TokenKind::RBracket | TokenKind::Eof | TokenKind::Newline
        ) {
            let mut sign = 1_i64;
            if !first_term {
                match self.current_kind() {
                    TokenKind::Plus => {
                        self.advance();
                    }
                    TokenKind::Minus => {
                        self.advance();
                        sign = -1;
                    }
                    TokenKind::Newline => {
                        // The operand continues on the next line only after a
                        // separator; without one the brackets are unterminated.
                        self.diagnostics.push(Diagnostic::error(
                            codes::EXPECTED_BRACKET,
                            "expected ']' to close memory operand before the end of the line",
                            self.current().span,
                        ));
                        self.skip_to_bracket_end();
                        return None;
                    }
                    _ => {
                        self.diagnostics.push(Diagnostic::error(
                            codes::EXPECTED_BRACKET,
                            "expected '+', '-' or ']' in memory operand",
                            self.current().span,
                        ));
                        self.skip_to_bracket_end();
                        return None;
                    }
                }
            } else if matches!(self.current_kind(), TokenKind::Plus) {
                self.advance();
            } else if matches!(self.current_kind(), TokenKind::Minus) {
                self.advance();
                sign = -1;
            }
            first_term = false;
            // `[BX +\n SI]` / `[BX + \n SI]` are one operand; the newline is
            // whitespace here because a separator already ended the term.
            while matches!(self.current_kind(), TokenKind::Newline) {
                newline_in_brackets = true;
                self.advance();
            }

            match self.current_kind().clone() {
                TokenKind::Identifier(name) => {
                    if let Some(register) = Register::from_name(&name) {
                        if register.is_segment() {
                            let segment_span = self.current().span;
                            self.advance();
                            if matches!(self.current_kind(), TokenKind::Colon) {
                                self.advance();
                                // One message for every override spelling, so a
                                // statement never reports the same limitation
                                // twice with different wording.
                                self.report_segment_override(
                                    segment_span.merge(self.tokens[self.position - 2].span),
                                );
                                first_term = true;
                                continue;
                            }
                            self.diagnostics.push(Diagnostic::error(
                                codes::INVALID_ADDRESSING,
                                format!(
                                    "segment register {} cannot be used as an address register",
                                    register.name()
                                ),
                                segment_span,
                            ));
                            continue;
                        }
                        if sign < 0 {
                            self.diagnostics.push(Diagnostic::error(
                                codes::INVALID_ADDRESSING,
                                "address registers cannot be negated",
                                self.current().span,
                            ));
                        }
                        let register_span = self.current().span;
                        self.advance();
                        if !(register.is_address_base() || register.is_address_index()) {
                            self.diagnostics.push(Diagnostic::error(
                                codes::INVALID_ADDRESSING,
                                format!(
                                    "{} cannot be used in a 16-bit memory address",
                                    register.name()
                                ),
                                register_span,
                            ));
                        } else {
                            registers.push((register, register_span));
                        }
                    } else if is_unsupported_register(&name.to_ascii_uppercase()) {
                        let span = self.current().span;
                        self.advance();
                        self.diagnostics.push(Diagnostic::error(
                            codes::UNSUPPORTED_FORM,
                            format!(
                                "{} cannot be used in an 8086 memory address",
                                name.to_ascii_uppercase()
                            ),
                            span,
                        ));
                    } else if name.eq_ignore_ascii_case("OFFSET") {
                        self.diagnostics.push(Diagnostic::error(
                            codes::INVALID_ADDRESSING,
                            "OFFSET is not allowed inside a memory operand",
                            self.current().span,
                        ));
                        self.advance();
                    } else {
                        if sign < 0 {
                            self.diagnostics.push(Diagnostic::error(
                                codes::INVALID_ADDRESSING,
                                "a symbol displacement cannot be negated",
                                self.current().span,
                            ));
                        }
                        if symbol.is_some() {
                            self.diagnostics.push(Diagnostic::error(
                                codes::INVALID_ADDRESSING,
                                "a memory operand may reference only one symbol",
                                self.current().span,
                            ));
                        } else {
                            symbol = Some((name, self.current().span));
                        }
                        self.advance();
                    }
                }
                TokenKind::Number(value) => {
                    addend = addend.saturating_add(sign * value);
                    self.advance();
                }
                _ => {
                    self.diagnostics.push(Diagnostic::error(
                        codes::INVALID_ADDRESSING,
                        format!(
                            "expected a register, symbol or number in memory operand, found {}",
                            self.current_kind().describe()
                        ),
                        self.current().span,
                    ));
                    self.skip_to_bracket_end();
                    return None;
                }
            }
        }

        if !matches!(self.current_kind(), TokenKind::RBracket) {
            self.diagnostics.push(Diagnostic::error(
                codes::EXPECTED_BRACKET,
                "expected ']' to close memory operand",
                self.current().span,
            ));
            return None;
        }
        let close = self.current().span;
        self.advance();

        if registers.is_empty() && symbol.is_none() && addend == 0 && first_term {
            self.diagnostics.push(Diagnostic::error(
                codes::EXPECTED_OPERAND,
                "empty memory operand",
                open.merge(close),
            ));
        }

        let (base, index) = self.classify_address_registers(&registers, open);
        let displacement = match symbol {
            Some((name, symbol_span)) => Expr::symbol(name, addend, false, symbol_span),
            None => Expr::constant(addend, open.merge(close)),
        };

        Some(MemoryOperand {
            size,
            base,
            index,
            displacement,
            newline_in_brackets,
            segment_override: false,
            span: open.merge(close),
        })
    }

    /// Report an unsupported segment override prefix.
    fn report_segment_override(&mut self, span: Span) {
        self.diagnostics.push(Diagnostic::error(
            codes::UNSUPPORTED_FORM,
            "segment override prefixes are not supported; the operand always uses \
             the default segment for its address registers",
            span,
        ));
    }

    /// Parse `SEG:[...]` or `SEG:symbol` after a segment register and colon.
    ///
    /// Segment override prefixes are a real 8086 feature that this assembler
    /// does not implement yet. The override is reported once, from here, and
    /// the operand is still parsed so the rest of the statement is checked.
    fn parse_segment_override(&mut self, size: Option<Size>) -> Option<Operand> {
        let segment_span = self.current().span;
        self.advance(); // segment register
        let colon_span = self.current().span;
        self.advance(); // ':'
        self.report_segment_override(segment_span.merge(colon_span));

        if matches!(self.current_kind(), TokenKind::LBracket) {
            return self.parse_memory(size).map(|mut memory| {
                memory.segment_override = true;
                Operand::Memory(memory)
            });
        }
        if let TokenKind::Identifier(name) = self.current_kind().clone() {
            if Register::from_name(&name).is_none() {
                let expression = self.parse_expr(true)?;
                let span = segment_span.merge(expression.span);
                return Some(Operand::Memory(MemoryOperand {
                    size,
                    base: None,
                    index: None,
                    displacement: expression,
                    newline_in_brackets: false,
                    segment_override: true,
                    span,
                }));
            }
        }
        None
    }

    fn classify_address_registers(
        &mut self,
        registers: &[(Register, Span)],
        memory_span: Span,
    ) -> (Option<Register>, Option<Register>) {
        if registers.len() > 2 {
            self.diagnostics.push(Diagnostic::error(
                codes::INVALID_ADDRESSING,
                "a memory operand can use at most two address registers",
                memory_span,
            ));
            return (None, None);
        }

        let mut base = None;
        let mut index = None;
        for &(register, span) in registers {
            if register.is_address_base() {
                if base.is_some() {
                    self.diagnostics.push(Diagnostic::error(
                        codes::INVALID_ADDRESSING,
                        format!(
                            "{} cannot be combined with another base register",
                            register.name()
                        ),
                        span,
                    ));
                } else {
                    base = Some(register);
                }
            } else if register.is_address_index() {
                if index.is_some() {
                    self.diagnostics.push(Diagnostic::error(
                        codes::INVALID_ADDRESSING,
                        format!(
                            "{} cannot be combined with another index register",
                            register.name()
                        ),
                        span,
                    ));
                } else {
                    index = Some(register);
                }
            }
        }

        (base, index)
    }

    fn current(&self) -> &Token {
        &self.tokens[self.position.min(self.tokens.len().saturating_sub(1))]
    }

    fn current_kind(&self) -> &TokenKind {
        &self.current().kind
    }

    fn peek_kind(&self, offset: usize) -> Option<&TokenKind> {
        self.tokens
            .get(self.position + offset)
            .map(|token| &token.kind)
    }

    fn advance(&mut self) {
        if self.position + 1 < self.tokens.len() {
            self.position += 1;
        }
    }

    fn at_eof(&self) -> bool {
        matches!(self.current_kind(), TokenKind::Eof)
    }

    fn at_line_end(&self) -> bool {
        matches!(self.current_kind(), TokenKind::Newline | TokenKind::Eof)
    }

    fn consume_line_end(&mut self) {
        if matches!(self.current_kind(), TokenKind::Newline) {
            self.advance();
        }
    }

    fn skip_line(&mut self) {
        while !self.at_line_end() {
            self.advance();
        }
        self.consume_line_end();
    }

    fn skip_to_bracket_end(&mut self) {
        while !matches!(
            self.current_kind(),
            TokenKind::RBracket | TokenKind::Newline | TokenKind::Eof
        ) {
            self.advance();
        }
        if matches!(self.current_kind(), TokenKind::RBracket) {
            self.advance();
        }
    }
}

fn is_unsupported_register(name: &str) -> bool {
    matches!(
        name,
        "EAX"
            | "EBX"
            | "ECX"
            | "EDX"
            | "ESI"
            | "EDI"
            | "EBP"
            | "ESP"
            | "EIP"
            | "EFLAGS"
            | "RAX"
            | "RBX"
            | "RCX"
            | "RDX"
            | "RSI"
            | "RDI"
            | "RBP"
            | "RSP"
            | "RIP"
            | "RFLAGS"
            | "IP"
            | "FLAGS"
    )
}

fn is_unsupported_directive(word: &str) -> bool {
    let upper = word.to_ascii_uppercase();
    let upper = upper.trim_start_matches('.');
    matches!(
        upper,
        "MODEL"
            | "STACK"
            | "DATA"
            | "CODE"
            | "SEGMENT"
            | "ENDS"
            | "ASSUME"
            | "ORG"
            | "END"
            | "EQU"
            | "PROC"
            | "ENDP"
            | "INCLUDE"
            | "PUBLIC"
            | "EXTERN"
            | "EXTRN"
            | "DUP"
            | "ALIGN"
            | "EVEN"
            | "TITLE"
            | "PAGE"
            | "TEXTEQU"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::tokenize;

    fn parse_ok(source: &str) -> Program {
        let lexed = tokenize(source);
        assert!(lexed.diagnostics.is_empty(), "{:?}", lexed.diagnostics);
        let parsed = parse(&lexed.tokens);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        parsed.program
    }

    #[test]
    fn parses_labels_on_their_own_line_and_instruction() {
        let program = parse_ok("start:\n  MOV AX, BX");
        assert_eq!(program.items.len(), 2);
        assert!(matches!(&program.items[1].kind, ItemKind::Instruction(_)));
    }

    #[test]
    fn parses_byte_and_word_memory_qualifiers() {
        let program = parse_ok("MOV BYTE PTR [BX+SI], 5\nMOV WORD PTR [BP], AX");
        let ItemKind::Instruction(first) = &program.items[0].kind else {
            panic!("instruction");
        };
        let Operand::Memory(memory) = &first.operands[0] else {
            panic!("memory");
        };
        assert_eq!(memory.size, Some(Size::Byte));
        assert_eq!(memory.base, Some(Register::Bx));
        assert_eq!(memory.index, Some(Register::Si));
    }

    #[test]
    fn rejects_three_address_registers() {
        let lexed = tokenize("MOV AX, [BX+SI+DI]");
        let parsed = parse(&lexed.tokens);
        assert!(parsed
            .diagnostics
            .iter()
            .any(|diagnostic| { diagnostic.code == codes::INVALID_ADDRESSING }));
    }

    #[test]
    fn rejects_ax_as_an_address_register() {
        let lexed = tokenize("MOV AX, [AX]");
        let parsed = parse(&lexed.tokens);
        assert!(parsed
            .diagnostics
            .iter()
            .any(|diagnostic| { diagnostic.code == codes::INVALID_ADDRESSING }));
    }

    #[test]
    fn distinguishes_unknown_and_unsupported_instructions() {
        let unknown = parse(&tokenize("FROB AX").tokens);
        assert_eq!(unknown.diagnostics[0].code, codes::UNKNOWN_INSTRUCTION);

        let unsupported = parse(&tokenize("XCHG AX, BX").tokens);
        assert_eq!(
            unsupported.diagnostics[0].code,
            codes::UNSUPPORTED_INSTRUCTION
        );
    }

    #[test]
    fn parses_data_strings_and_uninitialized_values() {
        let program = parse_ok("name: DB 'Hi', 0, ?\nDW 10, -2");
        let ItemKind::Data(first) = &program.items[1].kind else {
            panic!("data");
        };
        assert_eq!(first.values.len(), 3);
        assert_eq!(first.values[0], DataValue::String(vec![b'H', b'i']));
        assert_eq!(first.values[2], DataValue::Uninitialized);
    }

    #[test]
    fn reports_unsupported_directives() {
        let parsed = parse(&tokenize(".MODEL small").tokens);
        assert_eq!(parsed.diagnostics[0].code, codes::UNSUPPORTED_DIRECTIVE);
    }
}
