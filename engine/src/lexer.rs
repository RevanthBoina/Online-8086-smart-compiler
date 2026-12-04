//! Lexer for the supported 8086 assembly dialect.
//!
//! The lexer is intentionally independent from the parser: it only produces
//! tokens and positional diagnostics. Newlines are significant because the
//! assembler accepts one statement per line.

use crate::diagnostics::{codes, Diagnostic, Span};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    Identifier(String),
    Number(i64),
    Str(Vec<u8>),
    Comma,
    Colon,
    LBracket,
    RBracket,
    Plus,
    Minus,
    Question,
    Newline,
    Eof,
}

impl TokenKind {
    pub fn describe(&self) -> String {
        match self {
            Self::Identifier(value) => format!("identifier '{value}'"),
            Self::Number(value) => format!("number '{value}'"),
            Self::Str(_) => "string".to_string(),
            Self::Comma => "','".to_string(),
            Self::Colon => "':'".to_string(),
            Self::LBracket => "'['".to_string(),
            Self::RBracket => "']'".to_string(),
            Self::Plus => "'+'".to_string(),
            Self::Minus => "'-'".to_string(),
            Self::Question => "'?'".to_string(),
            Self::Newline => "end of line".to_string(),
            Self::Eof => "end of input".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl Token {
    pub fn new(kind: TokenKind, span: Span) -> Self {
        Self { kind, span }
    }
}

#[derive(Debug, Clone, Default)]
pub struct LexResult {
    pub tokens: Vec<Token>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Tokenise ASCII assembly source. Errors are recovered per token so that the
/// parser can still report independent syntax errors.
pub fn tokenize(source: &str) -> LexResult {
    let mut lexer = Lexer {
        source: source.as_bytes(),
        index: 0,
        line: 1,
        column: 1,
        result: LexResult::default(),
    };
    lexer.run();
    lexer.result
}

struct Lexer<'a> {
    source: &'a [u8],
    index: usize,
    line: u32,
    column: u32,
    result: LexResult,
}

impl Lexer<'_> {
    fn run(&mut self) {
        while let Some(byte) = self.peek() {
            match byte {
                b' ' | b'\t' | b'\r' => {
                    self.advance();
                }
                b'\n' => {
                    let span = self.current_span(1);
                    self.advance();
                    self.push(TokenKind::Newline, span);
                }
                b';' => self.skip_comment(),
                b',' => self.single(TokenKind::Comma),
                b':' => self.single(TokenKind::Colon),
                b'[' => self.single(TokenKind::LBracket),
                b']' => self.single(TokenKind::RBracket),
                b'+' => self.single(TokenKind::Plus),
                b'-' => self.single(TokenKind::Minus),
                b'?' => self.single(TokenKind::Question),
                b'"' | b'\'' => self.string(byte),
                byte if byte.is_ascii_digit() => self.number(),
                byte if is_identifier_start(byte) => self.identifier(),
                _ => {
                    let span = self.current_span(1);
                    let character = self.advance() as char;
                    self.result.diagnostics.push(Diagnostic::error(
                        codes::UNEXPECTED_CHARACTER,
                        format!("unexpected character '{character}'"),
                        span,
                    ));
                }
            }
        }

        let span = self.current_span(0);
        self.push(TokenKind::Eof, span);
    }

    fn peek(&self) -> Option<u8> {
        self.source.get(self.index).copied()
    }

    fn advance(&mut self) -> u8 {
        let byte = self.source[self.index];
        self.index += 1;
        if byte == b'\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        byte
    }

    fn current_span(&self, length: u32) -> Span {
        Span::new(self.index, self.line, self.column, length)
    }

    fn push(&mut self, kind: TokenKind, span: Span) {
        self.result.tokens.push(Token::new(kind, span));
    }

    fn single(&mut self, kind: TokenKind) {
        let span = self.current_span(1);
        self.advance();
        self.push(kind, span);
    }

    fn skip_comment(&mut self) {
        while let Some(byte) = self.peek() {
            if byte == b'\n' {
                break;
            }
            self.advance();
        }
    }

    fn identifier(&mut self) {
        let start = self.index;
        while let Some(byte) = self.peek() {
            if !is_identifier_continue(byte) {
                break;
            }
            self.advance();
        }
        let span = Span::new(
            start,
            self.line,
            self.column - (self.index - start) as u32,
            (self.index - start) as u32,
        );
        let text = String::from_utf8_lossy(&self.source[start..self.index]).into_owned();
        self.push(TokenKind::Identifier(text), span);
    }

    fn number(&mut self) {
        let start = self.index;
        let start_line = self.line;
        let start_column = self.column;
        while let Some(byte) = self.peek() {
            if !byte.is_ascii_alphanumeric() {
                break;
            }
            self.advance();
        }
        let literal = String::from_utf8_lossy(&self.source[start..self.index]).into_owned();
        let span = Span::new(start, start_line, start_column, (self.index - start) as u32);

        match parse_number_literal(&literal) {
            Ok(value) => self.push(TokenKind::Number(value), span),
            Err(message) => {
                self.result.diagnostics.push(Diagnostic::error(
                    codes::INVALID_NUMBER,
                    format!("{message}: '{literal}'"),
                    span,
                ));
                // Keep the token stream moving; the error makes assembly fail.
                self.push(TokenKind::Number(0), span);
            }
        }
    }

    fn string(&mut self, quote: u8) {
        let start = self.index;
        let start_line = self.line;
        let start_column = self.column;
        self.advance(); // opening quote
        let mut value = Vec::new();
        let mut terminated = false;

        while let Some(byte) = self.peek() {
            if byte == quote {
                self.advance();
                terminated = true;
                break;
            }
            if byte == b'\n' {
                break;
            }
            if byte == b'\\' {
                let escape_span = self.current_span(1);
                self.advance();
                match self.peek() {
                    Some(b'n') => {
                        self.advance();
                        value.push(b'\n');
                    }
                    Some(b'r') => {
                        self.advance();
                        value.push(b'\r');
                    }
                    Some(b't') => {
                        self.advance();
                        value.push(b'\t');
                    }
                    Some(b'0') => {
                        self.advance();
                        value.push(0);
                    }
                    Some(b'\\') => {
                        self.advance();
                        value.push(b'\\');
                    }
                    Some(other) if other == quote => {
                        self.advance();
                        value.push(quote);
                    }
                    Some(_) => {
                        let character = self.advance() as char;
                        self.result.diagnostics.push(Diagnostic::error(
                            codes::INVALID_ESCAPE,
                            format!("unsupported escape '\\{character}'"),
                            escape_span,
                        ));
                    }
                    None => break,
                }
                continue;
            }
            if byte >= 0x80 {
                let bad_span = self.current_span(1);
                self.result.diagnostics.push(Diagnostic::error(
                    codes::NON_ASCII_STRING,
                    "string literals must contain ASCII bytes",
                    bad_span,
                ));
            }
            value.push(self.advance());
        }

        let span = Span::new(start, start_line, start_column, (self.index - start) as u32);
        if !terminated {
            self.result.diagnostics.push(Diagnostic::error(
                codes::UNTERMINATED_STRING,
                "unterminated string literal",
                span,
            ));
        }
        self.push(TokenKind::Str(value), span);
    }
}

fn is_identifier_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'.' | b'@')
}

fn is_identifier_continue(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'@')
}

/// Parse decimal, `1234h`, `0x1234` and `1010b` literals.
///
/// A hex literal with an `h` suffix must begin with a decimal digit. That keeps
/// names such as `Ah` (the high-byte register) unambiguous.
pub fn parse_number_literal(literal: &str) -> Result<i64, &'static str> {
    let (radix, digits) = if let Some(rest) = literal
        .strip_prefix("0x")
        .or_else(|| literal.strip_prefix("0X"))
    {
        (16, rest)
    } else if let Some(rest) = literal
        .strip_suffix('h')
        .or_else(|| literal.strip_suffix('H'))
    {
        (16, rest)
    } else if let Some(rest) = literal
        .strip_suffix('b')
        .or_else(|| literal.strip_suffix('B'))
    {
        (2, rest)
    } else {
        (10, literal)
    };

    if digits.is_empty() {
        return Err("missing digits");
    }
    if radix == 10 && !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("invalid decimal literal");
    }
    if radix == 2 && !digits.bytes().all(|byte| matches!(byte, b'0' | b'1')) {
        return Err("invalid binary literal");
    }
    if radix == 16 && !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("invalid hexadecimal literal");
    }

    let value = i64::from_str_radix(digits, radix).map_err(|_| "integer literal is too large")?;
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<TokenKind> {
        tokenize(source)
            .tokens
            .into_iter()
            .map(|token| token.kind)
            .collect()
    }

    #[test]
    fn tokenizes_instruction_and_operands() {
        assert_eq!(
            kinds("MOV AX, 10"),
            vec![
                TokenKind::Identifier("MOV".into()),
                TokenKind::Identifier("AX".into()),
                TokenKind::Comma,
                TokenKind::Number(10),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn parses_all_supported_number_formats() {
        assert_eq!(parse_number_literal("100"), Ok(100));
        assert_eq!(parse_number_literal("1234h"), Ok(0x1234));
        assert_eq!(parse_number_literal("0x1234"), Ok(0x1234));
        assert_eq!(parse_number_literal("1010b"), Ok(10));
        assert_eq!(parse_number_literal("0FFFFh"), Ok(65535));
        assert_eq!(parse_number_literal("0x"), Err("missing digits"));
        assert_eq!(parse_number_literal("102b"), Err("invalid binary literal"));
        assert_eq!(
            parse_number_literal("12g4h"),
            Err("invalid hexadecimal literal")
        );
    }

    #[test]
    fn ignores_comments_and_tracks_newlines() {
        let result = tokenize("MOV AL, 1 ; a comment\n\nHLT");
        assert!(result.diagnostics.is_empty());
        assert!(result
            .tokens
            .iter()
            .any(|token| matches!(token.kind, TokenKind::Newline)));
    }

    #[test]
    fn records_token_line_and_column() {
        let result = tokenize("MOV AX, 1\n  ADD BX, AX");
        let add = result
            .tokens
            .iter()
            .find(|token| matches!(&token.kind, TokenKind::Identifier(name) if name == "ADD"))
            .expect("ADD token");
        assert_eq!(add.span.line, 2);
        assert_eq!(add.span.column, 3);
    }

    #[test]
    fn decodes_strings_and_reports_unterminated_strings() {
        let valid = tokenize("DB \"hi\\n\"");
        assert_eq!(
            valid.tokens[1].kind,
            TokenKind::Str(vec![b'h', b'i', b'\n'])
        );
        assert!(valid.diagnostics.is_empty());

        let invalid = tokenize("DB \"oops\n");
        assert_eq!(invalid.diagnostics[0].code, codes::UNTERMINATED_STRING);
    }

    #[test]
    fn rejects_unknown_characters() {
        let result = tokenize("MOV AX, $");
        assert_eq!(result.diagnostics[0].code, codes::UNEXPECTED_CHARACTER);
    }
}
