//! Lexer for the QubitForge DSL.
//!
//! Converts raw source text into a stream of [`Token`]s with exact source
//! [`Span`] tracking. Comments begin with `#` and extend to the end of line.

use crate::diagnostics::{Diagnostic, Span};

/// Classification of a lexical token.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    /// Identifier or keyword (e.g., `qubits`, `H`, `CNOT`, `RX`, `pi`).
    Ident(String),
    /// Non-negative integer literal.
    Int(usize),
    /// Floating-point literal (used for parameterized rotation gates).
    Float(f64),
    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `[`
    LBracket,
    /// `]`
    RBracket,
    /// `{`
    LBrace,
    /// `}`
    RBrace,
    /// `==`
    EqEq,
    /// `,`
    Comma,
    /// End of a logical line / statement.
    Newline,
    /// End of input.
    Eof,
}

/// A token paired with its source span.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl Token {
    pub fn new(kind: TokenKind, span: Span) -> Self {
        Self { kind, span }
    }
}

/// Tokenize QubitForge DSL source code.
///
/// Errors are collected across the entire file so users receive all lexical
/// diagnostics in a single compiler invocation.
pub fn lex(source: &str) -> Result<Vec<Token>, Vec<Diagnostic>> {
    let bytes = source.as_bytes();
    let mut pos = 0usize;
    let mut line = 1usize;
    let mut col = 1usize;
    let mut tokens = Vec::new();
    let mut errors = Vec::new();

    while pos < bytes.len() {
        let ch = bytes[pos] as char;
        match ch {
            ' ' | '\t' | '\r' => {
                pos += 1;
                col += 1;
            }
            '\n' => {
                let span = Span::new(pos, pos + 1, line, col);
                tokens.push(Token::new(TokenKind::Newline, span));
                pos += 1;
                line += 1;
                col = 1;
            }
            '#' => {
                while pos < bytes.len() && bytes[pos] != b'\n' {
                    pos += 1;
                    col += 1;
                }
            }
            '(' => {
                tokens.push(Token::new(
                    TokenKind::LParen,
                    Span::new(pos, pos + 1, line, col),
                ));
                pos += 1;
                col += 1;
            }
            ')' => {
                tokens.push(Token::new(
                    TokenKind::RParen,
                    Span::new(pos, pos + 1, line, col),
                ));
                pos += 1;
                col += 1;
            }
            ',' => {
                tokens.push(Token::new(
                    TokenKind::Comma,
                    Span::new(pos, pos + 1, line, col),
                ));
                pos += 1;
                col += 1;
            }
            '[' => {
                tokens.push(Token::new(
                    TokenKind::LBracket,
                    Span::new(pos, pos + 1, line, col),
                ));
                pos += 1;
                col += 1;
            }
            ']' => {
                tokens.push(Token::new(
                    TokenKind::RBracket,
                    Span::new(pos, pos + 1, line, col),
                ));
                pos += 1;
                col += 1;
            }
            '{' => {
                tokens.push(Token::new(
                    TokenKind::LBrace,
                    Span::new(pos, pos + 1, line, col),
                ));
                pos += 1;
                col += 1;
            }
            '}' => {
                tokens.push(Token::new(
                    TokenKind::RBrace,
                    Span::new(pos, pos + 1, line, col),
                ));
                pos += 1;
                col += 1;
            }
            '=' => {
                if pos + 1 < bytes.len() && bytes[pos + 1] == b'=' {
                    tokens.push(Token::new(
                        TokenKind::EqEq,
                        Span::new(pos, pos + 2, line, col),
                    ));
                    pos += 2;
                    col += 2;
                } else {
                    let span = Span::new(pos, pos + 1, line, col);
                    errors.push(Diagnostic::error(
                        "E004",
                        "unexpected '=' (did you mean '=='?)",
                        Some(span),
                    ));
                    pos += 1;
                    col += 1;
                }
            }
            '-' | '0'..='9' => {
                let start = pos;
                let start_col = col;
                let is_negative = ch == '-';
                if is_negative {
                    pos += 1;
                    col += 1;
                }
                let digits_start = pos;
                while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                    pos += 1;
                    col += 1;
                }
                let mut is_float = false;
                if pos < bytes.len() && bytes[pos] == b'.' {
                    is_float = true;
                    pos += 1;
                    col += 1;
                    while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                        pos += 1;
                        col += 1;
                    }
                }
                if pos < bytes.len() && (bytes[pos] == b'e' || bytes[pos] == b'E') {
                    is_float = true;
                    pos += 1;
                    col += 1;
                    if pos < bytes.len() && (bytes[pos] == b'+' || bytes[pos] == b'-') {
                        pos += 1;
                        col += 1;
                    }
                    while pos < bytes.len() && bytes[pos].is_ascii_digit() {
                        pos += 1;
                        col += 1;
                    }
                }

                let span = Span::new(start, pos, line, start_col);
                let text = &source[start..pos];

                if is_negative && digits_start == pos {
                    errors.push(Diagnostic::error(
                        "E001",
                        "unexpected '-' without digits",
                        Some(span),
                    ));
                    continue;
                }

                if is_float || is_negative {
                    match text.parse::<f64>() {
                        Ok(v) if v.is_finite() => {
                            tokens.push(Token::new(TokenKind::Float(v), span));
                        }
                        _ => {
                            errors.push(Diagnostic::error(
                                "E002",
                                format!("invalid numeric literal '{text}'"),
                                Some(span),
                            ));
                        }
                    }
                } else {
                    match text.parse::<usize>() {
                        Ok(v) => tokens.push(Token::new(TokenKind::Int(v), span)),
                        Err(_) => errors.push(Diagnostic::error(
                            "E003",
                            format!("integer literal '{text}' is out of range"),
                            Some(span),
                        )),
                    }
                }
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                let start = pos;
                let start_col = col;
                while pos < bytes.len() {
                    let b = bytes[pos];
                    if b.is_ascii_alphanumeric() || b == b'_' {
                        pos += 1;
                        col += 1;
                    } else {
                        break;
                    }
                }
                let span = Span::new(start, pos, line, start_col);
                tokens.push(Token::new(
                    TokenKind::Ident(source[start..pos].to_string()),
                    span,
                ));
            }
            _ => {
                let ch_str = source[pos..].chars().next().unwrap_or('?');
                let ch_len = ch_str.len_utf8();
                let span = Span::new(pos, pos + ch_len, line, col);
                errors.push(Diagnostic::error(
                    "E004",
                    format!("unexpected character '{ch_str}'"),
                    Some(span),
                ));
                pos += ch_len;
                col += 1;
            }
        }
    }

    tokens.push(Token::new(TokenKind::Eof, Span::new(pos, pos, line, col)));

    if errors.is_empty() {
        Ok(tokens)
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_basic_circuit() {
        let src = "# comment\nqubits 2\nH 0\nCNOT 0 1\n";
        let tokens = lex(src).unwrap();
        let kinds: Vec<&TokenKind> = tokens.iter().map(|t| &t.kind).collect();
        assert_eq!(
            kinds,
            vec![
                &TokenKind::Newline,
                &TokenKind::Ident("qubits".into()),
                &TokenKind::Int(2),
                &TokenKind::Newline,
                &TokenKind::Ident("H".into()),
                &TokenKind::Int(0),
                &TokenKind::Newline,
                &TokenKind::Ident("CNOT".into()),
                &TokenKind::Int(0),
                &TokenKind::Int(1),
                &TokenKind::Newline,
                &TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn tokenizes_parameterized_gate() {
        let tokens = lex("RX(1.570796) 0").unwrap();
        assert_eq!(tokens[0].kind, TokenKind::Ident("RX".into()));
        assert_eq!(tokens[1].kind, TokenKind::LParen);
        assert_eq!(tokens[2].kind, TokenKind::Float(1.570796));
        assert_eq!(tokens[3].kind, TokenKind::RParen);
        assert_eq!(tokens[4].kind, TokenKind::Int(0));
    }

    #[test]
    fn tracks_spans_and_reports_bad_chars() {
        let errs = lex("qubits 1\n@ 0").unwrap_err();
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].code, "E004");
        assert_eq!(errs[0].span.unwrap().line, 2);
        assert_eq!(errs[0].span.unwrap().column, 1);
    }
}
