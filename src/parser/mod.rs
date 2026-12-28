//! Parser turning a [`Token`] stream into a QubitForge [`Program`] AST.
//!
//! Performs line-oriented error recovery so multiple syntax errors can be
//! reported in one pass.

use crate::ast::{AstGateKind, Param, Program, QubitOperand, Stmt};
use crate::diagnostics::{Diagnostic, Span};
use crate::lexer::{Token, TokenKind};

/// Parse a slice of tokens into an AST [`Program`].
pub fn parse(tokens: &[Token]) -> Result<Program, Vec<Diagnostic>> {
    let mut parser = Parser {
        tokens,
        pos: 0,
        errors: Vec::new(),
    };
    let program = parser.parse_program();
    if parser.errors.is_empty() {
        Ok(program)
    } else {
        Err(parser.errors)
    }
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    errors: Vec<Diagnostic>,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> &'a Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().expect("token stream must end with Eof"))
    }

    fn advance(&mut self) -> &'a Token {
        let tok = self.peek();
        if !matches!(tok.kind, TokenKind::Eof) {
            self.pos += 1;
        }
        tok
    }

    fn is_at_line_end(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Newline | TokenKind::Eof)
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline) {
            self.advance();
        }
    }

    fn sync_to_next_line(&mut self) {
        while !self.is_at_line_end() {
            self.advance();
        }
        if matches!(self.peek().kind, TokenKind::Newline) {
            self.advance();
        }
    }

    fn parse_program(&mut self) -> Program {
        let mut statements = Vec::new();
        loop {
            self.skip_newlines();
            if matches!(self.peek().kind, TokenKind::Eof) {
                break;
            }
            if let Some(stmt) = self.parse_statement() {
                statements.push(stmt);
            }
            self.expect_line_end();
        }
        Program { statements }
    }

    fn expect_line_end(&mut self) {
        if !self.is_at_line_end() {
            let tok = self.peek().clone();
            self.errors.push(Diagnostic::error(
                "E101",
                format!("unexpected trailing token {:?}", tok.kind),
                Some(tok.span),
            ));
            self.sync_to_next_line();
        } else if matches!(self.peek().kind, TokenKind::Newline) {
            self.advance();
        }
    }

    fn parse_statement(&mut self) -> Option<Stmt> {
        let head = self.advance().clone();
        let TokenKind::Ident(keyword) = head.kind else {
            self.errors.push(Diagnostic::error(
                "E102",
                "expected instruction name at start of line",
                Some(head.span),
            ));
            self.sync_to_next_line();
            return None;
        };

        let upper = keyword.to_ascii_uppercase();
        match upper.as_str() {
            "QUBITS" => self.parse_qubits_decl(head.span),
            "MEASURE" => self.parse_single_qubit_directive(head.span, "MEASURE", true),
            "RESET" => self.parse_single_qubit_directive(head.span, "RESET", false),
            "BARRIER" => self.parse_barrier(head.span),
            "IF" => self.parse_if(head.span),
            "REPEAT" => self.parse_repeat(head.span),
            _ => {
                if let Some(kind) = AstGateKind::parse(&upper) {
                    self.parse_gate(kind, head.span)
                } else {
                    self.errors.push(Diagnostic::error(
                        "E103",
                        format!("unknown or unsupported instruction '{keyword}'"),
                        Some(head.span),
                    ));
                    self.sync_to_next_line();
                    None
                }
            }
        }
    }

    fn parse_qubits_decl(&mut self, kw_span: Span) -> Option<Stmt> {
        if self.is_at_line_end() {
            self.errors.push(Diagnostic::error(
                "E104",
                "expected positive integer after 'qubits'",
                Some(kw_span),
            ));
            return None;
        }
        let tok = self.advance().clone();
        match tok.kind {
            TokenKind::Int(count) => Some(Stmt::QubitsDecl {
                count,
                span: kw_span.merge(tok.span),
            }),
            _ => {
                self.errors.push(Diagnostic::error(
                    "E104",
                    "qubit count must be a positive integer",
                    Some(tok.span),
                ));
                self.sync_to_next_line();
                None
            }
        }
    }

    fn parse_qubit_operand(&mut self, context: &str) -> Option<QubitOperand> {
        if self.is_at_line_end() {
            let span = self.peek().span;
            self.errors.push(Diagnostic::error(
                "E105",
                format!("expected qubit index for {context}"),
                Some(span),
            ));
            return None;
        }
        let tok = self.advance().clone();
        match tok.kind {
            TokenKind::Int(index) => Some(QubitOperand {
                index,
                span: tok.span,
            }),
            _ => {
                self.errors.push(Diagnostic::error(
                    "E106",
                    format!("expected non-negative integer qubit index for {context}"),
                    Some(tok.span),
                ));
                None
            }
        }
    }

    fn parse_single_qubit_directive(
        &mut self,
        kw_span: Span,
        name: &str,
        is_measure: bool,
    ) -> Option<Stmt> {
        let operand = self.parse_qubit_operand(name)?;
        let span = kw_span.merge(operand.span);
        if is_measure {
            Some(Stmt::Measure { operand, span })
        } else {
            Some(Stmt::Reset { operand, span })
        }
    }

    fn parse_barrier(&mut self, kw_span: Span) -> Option<Stmt> {
        let mut operands = Vec::new();
        let mut span = kw_span;
        while !self.is_at_line_end() {
            let op = self.parse_qubit_operand("BARRIER")?;
            span = span.merge(op.span);
            operands.push(op);
        }
        Some(Stmt::Barrier { operands, span })
    }

    fn parse_params(&mut self) -> Option<Vec<Param>> {
        if !matches!(self.peek().kind, TokenKind::LParen) {
            return Some(Vec::new());
        }
        self.advance(); // consume '('
        let mut params = Vec::new();
        if matches!(self.peek().kind, TokenKind::RParen) {
            self.advance();
            return Some(params);
        }
        loop {
            let tok = self.advance().clone();
            let value = match tok.kind {
                TokenKind::Float(v) => v,
                TokenKind::Int(v) => v as f64,
                TokenKind::Ident(ref name) if name.eq_ignore_ascii_case("pi") => {
                    std::f64::consts::PI
                }
                _ => {
                    self.errors.push(Diagnostic::error(
                        "E107",
                        "expected numeric angle or 'pi' in gate parameter list",
                        Some(tok.span),
                    ));
                    self.sync_to_next_line();
                    return None;
                }
            };
            params.push(Param {
                value,
                span: tok.span,
            });
            match self.peek().kind {
                TokenKind::Comma => {
                    self.advance();
                }
                TokenKind::RParen => {
                    self.advance();
                    break;
                }
                _ => {
                    let bad = self.peek().clone();
                    self.errors.push(Diagnostic::error(
                        "E108",
                        "expected ',' or ')' in gate parameter list",
                        Some(bad.span),
                    ));
                    self.sync_to_next_line();
                    return None;
                }
            }
        }
        Some(params)
    }

    fn parse_gate(&mut self, kind: AstGateKind, kw_span: Span) -> Option<Stmt> {
        let params = self.parse_params()?;
        let mut operands = Vec::new();
        let mut span = kw_span;
        while !self.is_at_line_end() {
            let op = self.parse_qubit_operand(kind.name())?;
            span = span.merge(op.span);
            operands.push(op);
        }
        Some(Stmt::Gate {
            kind,
            params,
            operands,
            span,
        })
    }

    fn parse_if(&mut self, kw_span: Span) -> Option<Stmt> {
        // Expect `c[<bit>] == <0|1> <stmt>`
        let reg_tok = self.advance().clone();
        match &reg_tok.kind {
            TokenKind::Ident(name) if name.eq_ignore_ascii_case("c") => {}
            _ => {
                self.errors.push(Diagnostic::error(
                    "E109",
                    "expected classical register 'c' in IF condition",
                    Some(reg_tok.span),
                ));
                self.sync_to_next_line();
                return None;
            }
        }

        if !matches!(self.peek().kind, TokenKind::LBracket) {
            let bad = self.peek().clone();
            self.errors.push(Diagnostic::error(
                "E109",
                "expected '[' after 'c' in IF condition",
                Some(bad.span),
            ));
            self.sync_to_next_line();
            return None;
        }
        self.advance();

        let bit_tok = self.advance().clone();
        let TokenKind::Int(clbit) = bit_tok.kind else {
            self.errors.push(Diagnostic::error(
                "E109",
                "expected non-negative integer classical bit index in IF condition",
                Some(bit_tok.span),
            ));
            self.sync_to_next_line();
            return None;
        };

        if !matches!(self.peek().kind, TokenKind::RBracket) {
            let bad = self.peek().clone();
            self.errors.push(Diagnostic::error(
                "E109",
                "expected ']' after classical bit index in IF condition",
                Some(bad.span),
            ));
            self.sync_to_next_line();
            return None;
        }
        self.advance();

        if !matches!(self.peek().kind, TokenKind::EqEq) {
            let bad = self.peek().clone();
            self.errors.push(Diagnostic::error(
                "E109",
                "expected '==' in IF condition",
                Some(bad.span),
            ));
            self.sync_to_next_line();
            return None;
        }
        self.advance();

        let val_tok = self.advance().clone();
        let value = match val_tok.kind {
            TokenKind::Int(0) => false,
            TokenKind::Int(1) => true,
            _ => {
                self.errors.push(Diagnostic::error(
                    "E109",
                    "IF condition value must be 0 or 1",
                    Some(val_tok.span),
                ));
                self.sync_to_next_line();
                return None;
            }
        };

        if self.is_at_line_end() {
            let bad = self.peek().clone();
            self.errors.push(Diagnostic::error(
                "E110",
                "expected instruction after IF condition",
                Some(bad.span),
            ));
            return None;
        }

        let body = self.parse_statement()?;
        let body_span = match &body {
            Stmt::QubitsDecl { span, .. }
            | Stmt::Gate { span, .. }
            | Stmt::Measure { span, .. }
            | Stmt::Reset { span, .. }
            | Stmt::Barrier { span, .. }
            | Stmt::If { span, .. }
            | Stmt::Repeat { span, .. } => *span,
        };

        Some(Stmt::If {
            clbit,
            clbit_span: bit_tok.span,
            value,
            body: Box::new(body),
            span: kw_span.merge(body_span),
        })
    }

    fn parse_repeat(&mut self, kw_span: Span) -> Option<Stmt> {
        let count_tok = self.advance().clone();
        let TokenKind::Int(count) = count_tok.kind else {
            self.errors.push(Diagnostic::error(
                "E111",
                "expected positive integer repeat count after REPEAT",
                Some(count_tok.span),
            ));
            self.sync_to_next_line();
            return None;
        };

        if !matches!(self.peek().kind, TokenKind::LBrace) {
            let bad = self.peek().clone();
            self.errors.push(Diagnostic::error(
                "E111",
                "expected '{' after REPEAT count",
                Some(bad.span),
            ));
            self.sync_to_next_line();
            return None;
        }
        self.advance();

        let mut body = Vec::new();
        let end_span;
        loop {
            self.skip_newlines();
            match self.peek().kind {
                TokenKind::RBrace => {
                    end_span = self.advance().span;
                    break;
                }
                TokenKind::Eof => {
                    self.errors.push(Diagnostic::error(
                        "E112",
                        "unclosed REPEAT block (missing '}')",
                        Some(kw_span),
                    ));
                    return None;
                }
                _ => {
                    if let Some(stmt) = self.parse_statement() {
                        body.push(stmt);
                    }
                    if !matches!(self.peek().kind, TokenKind::RBrace) {
                        self.expect_line_end();
                    }
                }
            }
        }

        Some(Stmt::Repeat {
            count,
            body,
            span: kw_span.merge(end_span),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;

    #[test]
    fn parses_bell_state() {
        let tokens = lex("qubits 2\nH 0\nCNOT 0 1\nMEASURE 0\nMEASURE 1\n").unwrap();
        let prog = parse(&tokens).unwrap();
        assert_eq!(prog.statements.len(), 5);
    }

    #[test]
    fn parses_rotation_with_pi() {
        let tokens = lex("qubits 1\nRZ(pi) 0\nRX(0.5) 0\n").unwrap();
        let prog = parse(&tokens).unwrap();
        assert_eq!(prog.statements.len(), 3);
        if let Stmt::Gate { kind, params, .. } = &prog.statements[1] {
            assert_eq!(*kind, AstGateKind::Rz);
            assert!((params[0].value - std::f64::consts::PI).abs() < 1e-12);
        } else {
            panic!("expected gate statement");
        }
    }

    #[test]
    fn rejects_unknown_instruction() {
        let tokens = lex("qubits 1\nTOFFOLI 0 1 2\n").unwrap();
        let errs = parse(&tokens).unwrap_err();
        assert_eq!(errs[0].code, "E103");
    }

    #[test]
    fn parses_classical_if_and_repeat() {
        let src = "qubits 2\nREPEAT 2 {\n  H 0\n  CNOT 0 1\n}\nMEASURE 0\nIF c[0] == 1 X 1\n";
        let tokens = lex(src).unwrap();
        let prog = parse(&tokens).unwrap();
        assert_eq!(prog.statements.len(), 4);
        assert!(matches!(prog.statements[1], Stmt::Repeat { count: 2, .. }));
        assert!(matches!(
            prog.statements[3],
            Stmt::If {
                clbit: 0,
                value: true,
                ..
            }
        ));
    }
}
