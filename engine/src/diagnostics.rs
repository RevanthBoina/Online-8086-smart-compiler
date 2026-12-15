//! Source locations and structured compiler diagnostics.
//!
//! Diagnostics are deliberately independent of any browser API. The JSON
//! boundary can serialise them later without changing the assembler.

use std::fmt;

/// Stable machine-readable diagnostic codes.
pub mod codes {
    pub const UNTERMINATED_STRING: &str = "E1001";
    pub const UNEXPECTED_CHARACTER: &str = "E1002";
    pub const INVALID_NUMBER: &str = "E1003";
    pub const INVALID_ESCAPE: &str = "E1004";
    pub const NON_ASCII_STRING: &str = "E1005";

    pub const EXPECTED_INSTRUCTION: &str = "E2001";
    pub const EXPECTED_OPERAND: &str = "E2002";
    pub const EXPECTED_COMMA: &str = "E2003";
    pub const EXPECTED_BRACKET: &str = "E2004";
    pub const EXPECTED_PTR: &str = "E2005";
    pub const TRAILING_TOKENS: &str = "E2006";
    pub const INVALID_LABEL: &str = "E2007";
    pub const EMPTY_DECLARATION: &str = "E2008";

    pub const UNKNOWN_INSTRUCTION: &str = "E3001";
    pub const UNSUPPORTED_INSTRUCTION: &str = "E3002";
    pub const OPERAND_COUNT: &str = "E3003";
    pub const OPERAND_TYPE: &str = "E3004";
    pub const OPERAND_SIZE: &str = "E3005";
    pub const AMBIGUOUS_SIZE: &str = "E3006";
    pub const IMMEDIATE_RANGE: &str = "E3007";
    pub const INVALID_ADDRESSING: &str = "E3008";
    pub const UNSUPPORTED_FORM: &str = "E3009";
    pub const DATA_RANGE: &str = "E3010";
    pub const PROGRAM_TOO_LARGE: &str = "E3011";

    pub const UNDEFINED_SYMBOL: &str = "E4001";
    pub const DUPLICATE_SYMBOL: &str = "E4002";
    pub const RESERVED_SYMBOL: &str = "E4003";
    pub const JUMP_RANGE: &str = "E4004";
    pub const UNSUPPORTED_DIRECTIVE: &str = "E4005";
    pub const INVALID_DATA_VALUE: &str = "E4006";

    pub const ENCODING_ERROR: &str = "E5001";
}

/// A half-open range in the original source.
///
/// Lines and columns are one-based. `length` is measured in bytes because the
/// accepted assembly dialect is ASCII.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    pub offset: usize,
    pub line: u32,
    pub column: u32,
    pub length: u32,
}

impl Span {
    pub const fn new(offset: usize, line: u32, column: u32, length: u32) -> Self {
        Self {
            offset,
            line,
            column,
            length,
        }
    }

    /// Smallest span covering both inputs.
    pub fn merge(self, other: Self) -> Self {
        let start = self.offset.min(other.offset);
        let end = (self.offset + self.length as usize).max(other.offset + other.length as usize);
        let (line, column) = if other.offset < self.offset {
            (other.line, other.column)
        } else {
            (self.line, self.column)
        };
        Self::new(start, line, column, (end.saturating_sub(start)) as u32)
    }
}

impl fmt::Display for Span {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}:{}", self.line, self.column)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: &'static str,
    pub message: String,
    pub span: Span,
}

impl Diagnostic {
    pub fn error(code: &'static str, message: impl Into<String>, span: Span) -> Self {
        Self {
            severity: Severity::Error,
            code,
            message: message.into(),
            span,
        }
    }

    pub fn warning(code: &'static str, message: impl Into<String>, span: Span) -> Self {
        Self {
            severity: Severity::Warning,
            code,
            message: message.into(),
            span,
        }
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}[{}] at {}: {}",
            self.severity.as_str(),
            self.code,
            self.span,
            self.message
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_spans_from_the_same_line() {
        let first = Span::new(4, 2, 5, 3);
        let second = Span::new(9, 2, 10, 2);
        assert_eq!(first.merge(second), Span::new(4, 2, 5, 7));
    }

    #[test]
    fn formats_a_diagnostic_with_its_location() {
        let diagnostic = Diagnostic::error(
            codes::UNDEFINED_SYMBOL,
            "unknown label",
            Span::new(8, 2, 3, 4),
        );
        assert_eq!(diagnostic.to_string(), "error[E4001] at 2:3: unknown label");
    }
}
