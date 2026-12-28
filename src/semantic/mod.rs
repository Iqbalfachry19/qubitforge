//! Semantic analysis and AST-to-IR lowering.
//!
//! Enforces:
//! - Exactly one positive `qubits N` declaration.
//! - Valid qubit index bounds (`0..N`) and classical bit bounds (`0..N`).
//! - Exact operand counts and parameter counts per gate.
//! - Distinct operands for two-qubit gates and barriers.
//! - Finite numeric gate parameters.
//! - Positive repeat counts (unrolled deterministically into IR).
//! - Measurement-dependency tracking (warnings for gates or repeated
//!   measurements on already-measured qubits without an intervening `RESET`,
//!   and for classical `IF` conditions referencing unmeasured classical bits).

use crate::ast::{AstGateKind, Program, QubitOperand, Stmt};
use crate::diagnostics::{Diagnostic, Span};
use crate::ir::{ClassicalCondition, ClbitId, GateOp, IrGateKind, Operation, QuantumIr, QubitId};
use std::collections::BTreeSet;

/// Result of successful semantic analysis.
#[derive(Debug, Clone)]
pub struct SemanticOutput {
    pub ir: QuantumIr,
    pub warnings: Vec<Diagnostic>,
}

/// Validate an AST [`Program`] and lower it into a typed [`QuantumIr`].
pub fn analyze(program: &Program) -> Result<SemanticOutput, Vec<Diagnostic>> {
    let mut ctx = SemanticCtx::new();

    // Pass 1: find top-level qubits declaration.
    let mut num_qubits: Option<(usize, Span)> = None;
    for stmt in &program.statements {
        if let Stmt::QubitsDecl { count, span } = *stmt {
            if count == 0 {
                ctx.errors.push(Diagnostic::error(
                    "E201",
                    "QUBITS count must be a positive integer",
                    Some(span),
                ));
            } else if num_qubits.is_some() {
                ctx.errors.push(Diagnostic::error(
                    "E202",
                    "duplicate QUBITS declaration",
                    Some(span),
                ));
            } else {
                num_qubits = Some((count, span));
            }
        }
    }

    let Some((n, _)) = num_qubits else {
        ctx.errors.push(Diagnostic::error(
            "E200",
            "missing 'qubits N' declaration",
            None,
        ));
        return Err(ctx.errors);
    };

    let needs_clbits = contains_measure_or_if(&program.statements);
    let num_clbits = if needs_clbits { n } else { 0 };
    let mut ir = QuantumIr::new(n, num_clbits);
    ctx.num_qubits = n;
    ctx.num_clbits = num_clbits;
    ctx.measured = vec![false; n];
    ctx.clbit_assigned = vec![false; num_clbits];

    // Pass 2: validate statements and lower to IR.
    for stmt in &program.statements {
        ctx.lower_stmt(stmt, None, &mut ir, true);
    }

    if ctx.errors.is_empty() {
        Ok(SemanticOutput {
            ir,
            warnings: ctx.warnings,
        })
    } else {
        Err(ctx.errors)
    }
}

fn contains_measure_or_if(stmts: &[Stmt]) -> bool {
    for stmt in stmts {
        match stmt {
            Stmt::Measure { .. } | Stmt::If { .. } => return true,
            Stmt::Repeat { body, .. } => {
                if contains_measure_or_if(body) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

struct SemanticCtx {
    num_qubits: usize,
    num_clbits: usize,
    measured: Vec<bool>,
    clbit_assigned: Vec<bool>,
    errors: Vec<Diagnostic>,
    warnings: Vec<Diagnostic>,
}

impl SemanticCtx {
    fn new() -> Self {
        Self {
            num_qubits: 0,
            num_clbits: 0,
            measured: Vec::new(),
            clbit_assigned: Vec::new(),
            errors: Vec::new(),
            warnings: Vec::new(),
        }
    }

    fn validate_qubit(&mut self, op: QubitOperand) -> Option<QubitId> {
        if op.index >= self.num_qubits {
            self.errors.push(Diagnostic::error(
                "E203",
                format!(
                    "qubit q[{}] is out of range (program declares {} qubit(s): valid 0..{})",
                    op.index,
                    self.num_qubits,
                    self.num_qubits - 1
                ),
                Some(op.span),
            ));
            None
        } else {
            Some(QubitId(op.index))
        }
    }

    fn lower_stmt(
        &mut self,
        stmt: &Stmt,
        condition: Option<ClassicalCondition>,
        ir: &mut QuantumIr,
        is_top_level: bool,
    ) {
        match stmt {
            Stmt::QubitsDecl { span, .. } => {
                if !is_top_level {
                    self.errors.push(Diagnostic::error(
                        "E202",
                        "QUBITS declaration is only allowed at top level",
                        Some(*span),
                    ));
                }
            }
            Stmt::Gate {
                kind,
                params,
                operands,
                span,
            } => {
                let expected_params = kind.expected_params();
                if params.len() != expected_params {
                    self.errors.push(Diagnostic::error(
                        "E204",
                        format!(
                            "gate {} expects {} parameter(s), got {}",
                            kind.name(),
                            expected_params,
                            params.len()
                        ),
                        Some(*span),
                    ));
                }

                let mut validated_params = Vec::with_capacity(params.len());
                for p in params {
                    if !p.value.is_finite() {
                        self.errors.push(Diagnostic::error(
                            "E205",
                            "gate parameter must be a finite real number",
                            Some(p.span),
                        ));
                    } else {
                        validated_params.push(p.value);
                    }
                }

                let expected_qubits = kind.expected_qubits();
                if operands.len() != expected_qubits {
                    self.errors.push(Diagnostic::error(
                        "E206",
                        format!(
                            "gate {} expects {} qubit operand(s), got {}",
                            kind.name(),
                            expected_qubits,
                            operands.len()
                        ),
                        Some(*span),
                    ));
                }

                let mut qubits = Vec::with_capacity(operands.len());
                for &op in operands {
                    if let Some(q) = self.validate_qubit(op) {
                        qubits.push(q);
                    }
                }

                if qubits.len() == 2 && qubits[0] == qubits[1] {
                    self.errors.push(Diagnostic::error(
                        "E207",
                        format!(
                            "two-qubit gate {} requires distinct qubit operands (got q[{}] twice)",
                            kind.name(),
                            qubits[0].index()
                        ),
                        Some(*span),
                    ));
                }

                if qubits.len() == expected_qubits && validated_params.len() == expected_params {
                    for &q in &qubits {
                        if self.measured[q.index()] {
                            self.warnings.push(
                                Diagnostic::warning(
                                    "W201",
                                    format!(
                                        "gate {} acts on q[{}] after measurement without RESET",
                                        kind.name(),
                                        q.index()
                                    ),
                                    Some(*span),
                                )
                                .with_note("insert RESET before reusing a measured qubit if a fresh |0> state is intended"),
                            );
                        }
                    }
                    ir.ops.push(Operation::Gate(GateOp {
                        kind: lower_gate_kind(*kind),
                        qubits,
                        params: validated_params,
                        condition,
                        span: Some(*span),
                    }));
                }
            }
            Stmt::Measure { operand, span } => {
                if let Some(q) = self.validate_qubit(*operand) {
                    if self.measured[q.index()] && condition.is_none() {
                        self.warnings.push(Diagnostic::warning(
                            "W202",
                            format!(
                                "q[{}] is measured again without an intervening gate or RESET",
                                q.index()
                            ),
                            Some(*span),
                        ));
                    }
                    self.measured[q.index()] = true;
                    if q.index() < self.clbit_assigned.len() {
                        self.clbit_assigned[q.index()] = true;
                    }
                    ir.ops.push(Operation::Measure {
                        qubit: q,
                        target: ClbitId(q.index()),
                        condition,
                        span: Some(*span),
                    });
                }
            }
            Stmt::Reset { operand, span } => {
                if condition.is_some() {
                    self.errors.push(Diagnostic::error(
                        "E211",
                        "conditional RESET inside IF is not supported",
                        Some(*span),
                    ));
                    return;
                }
                if let Some(q) = self.validate_qubit(*operand) {
                    self.measured[q.index()] = false;
                    ir.ops.push(Operation::Reset {
                        qubit: q,
                        span: Some(*span),
                    });
                }
            }
            Stmt::Barrier { operands, span } => {
                if condition.is_some() {
                    self.errors.push(Diagnostic::error(
                        "E211",
                        "BARRIER cannot be placed inside a classical IF condition",
                        Some(*span),
                    ));
                    return;
                }
                let mut qubits = Vec::new();
                if operands.is_empty() {
                    for i in 0..self.num_qubits {
                        qubits.push(QubitId(i));
                    }
                } else {
                    let mut seen = BTreeSet::new();
                    for &op in operands {
                        if let Some(q) = self.validate_qubit(op) {
                            if !seen.insert(q) {
                                self.errors.push(Diagnostic::error(
                                    "E208",
                                    format!("duplicate qubit q[{}] in BARRIER", q.index()),
                                    Some(op.span),
                                ));
                            } else {
                                qubits.push(q);
                            }
                        }
                    }
                }
                ir.ops.push(Operation::Barrier {
                    qubits,
                    span: Some(*span),
                });
            }
            Stmt::If {
                clbit,
                clbit_span,
                value,
                body,
                span,
            } => {
                if condition.is_some() {
                    self.errors.push(Diagnostic::error(
                        "E211",
                        "nested IF conditions are not supported",
                        Some(*span),
                    ));
                    return;
                }
                if *clbit >= self.num_clbits {
                    self.errors.push(Diagnostic::error(
                        "E210",
                        format!(
                            "classical bit c[{}] is out of range (valid 0..{})",
                            clbit,
                            self.num_clbits.saturating_sub(1)
                        ),
                        Some(*clbit_span),
                    ));
                    return;
                }
                if !self.clbit_assigned[*clbit] {
                    self.warnings.push(Diagnostic::warning(
                        "W203",
                        format!(
                            "classical condition reads c[{}] before any measurement writes to it",
                            clbit
                        ),
                        Some(*clbit_span),
                    ));
                }
                let cond = ClassicalCondition {
                    clbit: ClbitId(*clbit),
                    value: *value,
                };
                self.lower_stmt(body, Some(cond), ir, false);
            }
            Stmt::Repeat { count, body, span } => {
                if condition.is_some() {
                    self.errors.push(Diagnostic::error(
                        "E211",
                        "REPEAT blocks cannot be nested directly inside a classical IF condition",
                        Some(*span),
                    ));
                    return;
                }
                if *count == 0 {
                    self.errors.push(Diagnostic::error(
                        "E209",
                        "REPEAT count must be a positive integer",
                        Some(*span),
                    ));
                    return;
                }
                ir.metadata
                    .notes
                    .push(format!("unrolled REPEAT block (count={count})"));
                for _ in 0..*count {
                    for inner in body {
                        self.lower_stmt(inner, None, ir, false);
                    }
                }
            }
        }
    }
}

const fn lower_gate_kind(kind: AstGateKind) -> IrGateKind {
    match kind {
        AstGateKind::H => IrGateKind::H,
        AstGateKind::X => IrGateKind::X,
        AstGateKind::Y => IrGateKind::Y,
        AstGateKind::Z => IrGateKind::Z,
        AstGateKind::S => IrGateKind::S,
        AstGateKind::Sdg => IrGateKind::Sdg,
        AstGateKind::T => IrGateKind::T,
        AstGateKind::Tdg => IrGateKind::Tdg,
        AstGateKind::Rx => IrGateKind::Rx,
        AstGateKind::Ry => IrGateKind::Ry,
        AstGateKind::Rz => IrGateKind::Rz,
        AstGateKind::Cnot => IrGateKind::Cnot,
        AstGateKind::Cz => IrGateKind::Cz,
        AstGateKind::Swap => IrGateKind::Swap,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::lex;
    use crate::parser::parse;

    fn lower(src: &str) -> Result<SemanticOutput, Vec<Diagnostic>> {
        let tokens = lex(src)?;
        let ast = parse(&tokens)?;
        analyze(&ast)
    }

    #[test]
    fn rejects_missing_qubits() {
        let errs = lower("H 0\n").unwrap_err();
        assert_eq!(errs[0].code, "E200");
    }

    #[test]
    fn rejects_duplicate_cnot_operands() {
        let errs = lower("qubits 2\nCNOT 1 1\n").unwrap_err();
        assert_eq!(errs[0].code, "E207");
    }

    #[test]
    fn rejects_wrong_param_count() {
        let errs = lower("qubits 1\nRX 0\n").unwrap_err();
        assert_eq!(errs[0].code, "E204");
    }

    #[test]
    fn warns_on_gate_after_measure() {
        let out = lower("qubits 1\nH 0\nMEASURE 0\nX 0\n").unwrap();
        assert_eq!(out.warnings.len(), 1);
        assert_eq!(out.warnings[0].code, "W201");
    }

    #[test]
    fn reset_clears_measurement_warning() {
        let out = lower("qubits 1\nH 0\nMEASURE 0\nRESET 0\nX 0\n").unwrap();
        assert!(out.warnings.is_empty());
    }

    #[test]
    fn unrolls_repeat_blocks() {
        let out = lower("qubits 2\nREPEAT 3 {\n  H 0\n  CNOT 0 1\n}\n").unwrap();
        assert_eq!(out.ir.ops.len(), 6);
    }

    #[test]
    fn rejects_zero_repeat_count() {
        let errs = lower("qubits 1\nREPEAT 0 {\n  H 0\n}\n").unwrap_err();
        assert_eq!(errs[0].code, "E209");
    }

    #[test]
    fn warns_on_unmeasured_classical_condition() {
        let out = lower("qubits 2\nIF c[0] == 1 X 1\n").unwrap();
        assert_eq!(out.warnings[0].code, "W203");
    }
}
