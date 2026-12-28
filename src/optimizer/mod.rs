//! Semantics-preserving quantum circuit optimization passes.
//!
//! Every pass implements [`OptimizationPass`] and must preserve the unitary
//! action of the circuit (up to global phase) across barriers, measurements,
//! resets, and classical conditions.
//!
//! Included passes:
//! 1. [`IdentityEliminationPass`] — drops `RX(θ)`, `RY(θ)`, `RZ(θ)` where
//!    `θ ≡ 0 (mod 2π)`, since `R_P(2kπ) = (-1)^k I`.
//! 2. [`RotationFusionPass`] — merges consecutive same-axis rotations on the
//!    same qubit: `R_P(θ_1) R_P(θ_2) = R_P(θ_1 + θ_2)`.
//! 3. [`AdjacentInverseCancellationPass`] — cancels involutory pairs
//!    (`H·H`, `X·X`, `Y·Y`, `Z·Z`, `CNOT·CNOT`, `CZ·CZ`, `SWAP·SWAP`) and
//!    exact adjoint pairs (`S·SDG`, `T·TDG`) when no conflicting operation
//!    acts on any involved qubit in between.

use crate::ir::{GateOp, IrGateKind, Operation, QuantumIr};
use std::f64::consts::TAU;

const ANGLE_EPS: f64 = 1e-12;

/// Summary of changes made by a single pass run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PassReport {
    pub pass_name: &'static str,
    pub removed_ops: usize,
    pub fused_ops: usize,
    pub changed: bool,
}

/// Trait implemented by all QubitForge optimization passes.
pub trait OptimizationPass {
    fn name(&self) -> &'static str;
    fn run(&self, ir: &QuantumIr) -> (QuantumIr, PassReport);
}

/// Normalize an angle into `(-π, π]` for canonical comparison and output.
pub fn normalize_angle(theta: f64) -> f64 {
    let mut a = theta % TAU;
    if a <= -std::f64::consts::PI {
        a += TAU;
    } else if a > std::f64::consts::PI {
        a -= TAU;
    }
    if a.abs() < ANGLE_EPS {
        0.0
    } else {
        a
    }
}

/// Eliminates parameterized rotations equal to identity up to global phase.
///
/// Justification: For any Pauli axis `P ∈ {X, Y, Z}`,
/// `R_P(θ) = cos(θ/2) I - i sin(θ/2) P`.
/// When `θ = 2kπ` for `k ∈ ℤ`, `R_P(2kπ) = (-1)^k I`, which acts trivially on
/// all density matrices and statevectors up to an unobservable global phase.
pub struct IdentityEliminationPass;

impl OptimizationPass for IdentityEliminationPass {
    fn name(&self) -> &'static str {
        "identity-elimination"
    }

    fn run(&self, ir: &QuantumIr) -> (QuantumIr, PassReport) {
        let mut out = QuantumIr::new(ir.num_qubits, ir.num_clbits);
        out.metadata = ir.metadata.clone();
        let mut removed = 0usize;

        for op in &ir.ops {
            let is_identity = match op {
                Operation::Gate(g) if g.kind.is_parameterized() && g.params.len() == 1 => {
                    g.condition.is_none() && normalize_angle(g.params[0]).abs() < ANGLE_EPS
                }
                _ => false,
            };
            if is_identity {
                removed += 1;
            } else {
                out.ops.push(op.clone());
            }
        }

        let report = PassReport {
            pass_name: self.name(),
            removed_ops: removed,
            fused_ops: 0,
            changed: removed > 0,
        };
        (out, report)
    }
}

/// Returns `true` if `a` and `b` are exact inverse gate operations on the
/// same ordered qubit operands, with no classical feed-forward conditions.
fn are_inverse_gates(a: &GateOp, b: &GateOp) -> bool {
    if a.condition.is_some() || b.condition.is_some() {
        return false;
    }
    if a.qubits != b.qubits {
        return false;
    }
    if a.kind.is_parameterized() || b.kind.is_parameterized() {
        return false;
    }
    if a.kind.is_self_inverse() {
        return a.kind == b.kind;
    }
    a.kind.inverse() == b.kind
}

/// Cancels adjacent inverse gate pairs acting on the same qubit(s).
///
/// Justification: A gate `G` may be matched across operations on strictly
/// disjoint qubits because `(A ⊗ I)(I ⊗ B) = (I ⊗ B)(A ⊗ I)`. Matching is
/// strictly blocked by any gate, measurement, reset, or barrier touching
/// any qubit in `G`'s support.
pub struct AdjacentInverseCancellationPass;

impl OptimizationPass for AdjacentInverseCancellationPass {
    fn name(&self) -> &'static str {
        "adjacent-inverse-cancellation"
    }

    fn run(&self, ir: &QuantumIr) -> (QuantumIr, PassReport) {
        let mut out_ops: Vec<Option<Operation>> = Vec::with_capacity(ir.ops.len());
        // Tracks the index in `out_ops` of the latest unblocked op touching qubit q.
        let mut last_on_qubit: Vec<Option<usize>> = vec![None; ir.num_qubits];
        let mut removed = 0usize;

        for op in &ir.ops {
            let qubits = op.qubits();
            let mut cancelled = false;

            if let Operation::Gate(g) = op {
                if !qubits.is_empty() && g.condition.is_none() {
                    let candidate = last_on_qubit[qubits[0].index()];
                    let all_match_candidate = qubits
                        .iter()
                        .all(|&q| last_on_qubit[q.index()] == candidate && candidate.is_some());

                    if all_match_candidate {
                        if let Some(prev_idx) = candidate {
                            if let Some(Operation::Gate(prev_gate)) = &out_ops[prev_idx] {
                                if are_inverse_gates(prev_gate, g) {
                                    out_ops[prev_idx] = None;
                                    for &q in qubits {
                                        last_on_qubit[q.index()] = None;
                                    }
                                    removed += 2;
                                    cancelled = true;
                                }
                            }
                        }
                    }
                }
            }

            if !cancelled {
                let idx = out_ops.len();
                out_ops.push(Some(op.clone()));
                for &q in qubits {
                    if q.index() < last_on_qubit.len() {
                        last_on_qubit[q.index()] = Some(idx);
                    }
                }
            }
        }

        let mut out = QuantumIr::new(ir.num_qubits, ir.num_clbits);
        out.metadata = ir.metadata.clone();
        out.ops = out_ops.into_iter().flatten().collect();

        let report = PassReport {
            pass_name: self.name(),
            removed_ops: removed,
            fused_ops: 0,
            changed: removed > 0,
        };
        (out, report)
    }
}

/// Fuses consecutive parameterized rotations around the same Pauli axis on
/// the same qubit.
///
/// Justification: Generators commute with themselves, so
/// `R_P(θ_1) R_P(θ_2) = exp(-i θ_1 P/2) exp(-i θ_2 P/2) = exp(-i (θ_1+θ_2) P/2) = R_P(θ_1 + θ_2)`.
pub struct RotationFusionPass;

impl OptimizationPass for RotationFusionPass {
    fn name(&self) -> &'static str {
        "rotation-fusion"
    }

    fn run(&self, ir: &QuantumIr) -> (QuantumIr, PassReport) {
        let mut out_ops: Vec<Option<Operation>> = Vec::with_capacity(ir.ops.len());
        let mut last_on_qubit: Vec<Option<usize>> = vec![None; ir.num_qubits];
        let mut fused = 0usize;
        let mut removed = 0usize;

        for op in &ir.ops {
            let qubits = op.qubits();
            let mut merged = false;

            if let Operation::Gate(g) = op {
                if g.kind.is_parameterized()
                    && g.qubits.len() == 1
                    && g.params.len() == 1
                    && g.condition.is_none()
                {
                    let q = g.qubits[0];
                    if let Some(prev_idx) = last_on_qubit[q.index()] {
                        if let Some(Operation::Gate(prev_gate)) = &mut out_ops[prev_idx] {
                            if prev_gate.kind == g.kind
                                && prev_gate.qubits == g.qubits
                                && prev_gate.params.len() == 1
                                && prev_gate.condition.is_none()
                            {
                                let sum = normalize_angle(prev_gate.params[0] + g.params[0]);
                                if sum.abs() < ANGLE_EPS {
                                    out_ops[prev_idx] = None;
                                    last_on_qubit[q.index()] = None;
                                    removed += 2;
                                } else {
                                    prev_gate.params[0] = sum;
                                    fused += 1;
                                    removed += 1;
                                }
                                merged = true;
                            }
                        }
                    }
                }
            }

            if !merged {
                let idx = out_ops.len();
                out_ops.push(Some(op.clone()));
                for &q in qubits {
                    if q.index() < last_on_qubit.len() {
                        last_on_qubit[q.index()] = Some(idx);
                    }
                }
            }
        }

        let mut out = QuantumIr::new(ir.num_qubits, ir.num_clbits);
        out.metadata = ir.metadata.clone();
        out.ops = out_ops.into_iter().flatten().collect();

        let report = PassReport {
            pass_name: self.name(),
            removed_ops: removed,
            fused_ops: fused,
            changed: removed > 0 || fused > 0,
        };
        (out, report)
    }
}

/// Decomposes higher-level two-qubit gates into the `{H, CNOT}` basis.
///
/// Mathematical justifications (exact unitary equalities):
/// - `CZ(a, b) = (I ⊗ H) · CNOT(a, b) · (I ⊗ H)` because `H Z H = X`.
/// - `SWAP(a, b) = CNOT(a, b) · CNOT(b, a) · CNOT(a, b)`.
///
/// Conditional gates are left untouched to preserve classical feed-forward
/// semantics.
pub struct BasisDecomposePass;

impl OptimizationPass for BasisDecomposePass {
    fn name(&self) -> &'static str {
        "basis-decompose"
    }

    fn run(&self, ir: &QuantumIr) -> (QuantumIr, PassReport) {
        let mut out = QuantumIr::new(ir.num_qubits, ir.num_clbits);
        out.metadata = ir.metadata.clone();
        let mut decomposed = 0usize;

        for op in &ir.ops {
            match op {
                Operation::Gate(g) if g.condition.is_none() && g.kind == IrGateKind::Cz => {
                    let a = g.qubits[0];
                    let b = g.qubits[1];
                    out.ops.push(Operation::Gate(GateOp {
                        kind: IrGateKind::H,
                        qubits: vec![b],
                        params: Vec::new(),
                        condition: None,
                        span: g.span,
                    }));
                    out.ops.push(Operation::Gate(GateOp {
                        kind: IrGateKind::Cnot,
                        qubits: vec![a, b],
                        params: Vec::new(),
                        condition: None,
                        span: g.span,
                    }));
                    out.ops.push(Operation::Gate(GateOp {
                        kind: IrGateKind::H,
                        qubits: vec![b],
                        params: Vec::new(),
                        condition: None,
                        span: g.span,
                    }));
                    decomposed += 1;
                }
                Operation::Gate(g) if g.condition.is_none() && g.kind == IrGateKind::Swap => {
                    let a = g.qubits[0];
                    let b = g.qubits[1];
                    for (c, t) in [(a, b), (b, a), (a, b)] {
                        out.ops.push(Operation::Gate(GateOp {
                            kind: IrGateKind::Cnot,
                            qubits: vec![c, t],
                            params: Vec::new(),
                            condition: None,
                            span: g.span,
                        }));
                    }
                    decomposed += 1;
                }
                _ => out.ops.push(op.clone()),
            }
        }

        let report = PassReport {
            pass_name: self.name(),
            removed_ops: 0,
            fused_ops: decomposed,
            changed: decomposed > 0,
        };
        (out, report)
    }
}

/// Runs a sequence of optimization passes deterministically until a fixed
/// point is reached (bounded by `max_iterations`).
pub struct PassManager {
    passes: Vec<Box<dyn OptimizationPass>>,
    max_iterations: usize,
}

impl PassManager {
    pub fn new(max_iterations: usize) -> Self {
        Self {
            passes: Vec::new(),
            max_iterations: max_iterations.max(1),
        }
    }

    pub fn add_pass(&mut self, pass: Box<dyn OptimizationPass>) {
        self.passes.push(pass);
    }

    /// Default conservative, mathematically verified optimization pipeline.
    pub fn default_pipeline() -> Self {
        let mut pm = Self::new(8);
        pm.add_pass(Box::new(RotationFusionPass));
        pm.add_pass(Box::new(IdentityEliminationPass));
        pm.add_pass(Box::new(AdjacentInverseCancellationPass));
        pm
    }

    pub fn run(&self, ir: &QuantumIr) -> (QuantumIr, Vec<PassReport>) {
        let mut current = ir.clone();
        let mut reports = Vec::new();

        for _ in 0..self.max_iterations {
            let mut any_changed = false;
            for pass in &self.passes {
                let (next, report) = pass.run(&current);
                if report.changed {
                    any_changed = true;
                }
                reports.push(report);
                current = next;
            }
            if !any_changed {
                break;
            }
        }

        (current, reports)
    }
}

/// Convenience helper running [`PassManager::default_pipeline`].
pub fn optimize(ir: &QuantumIr) -> (QuantumIr, Vec<PassReport>) {
    PassManager::default_pipeline().run(ir)
}

#[allow(dead_code)]
fn _is_clifford(kind: IrGateKind) -> bool {
    matches!(
        kind,
        IrGateKind::H
            | IrGateKind::X
            | IrGateKind::Y
            | IrGateKind::Z
            | IrGateKind::S
            | IrGateKind::Sdg
            | IrGateKind::Cnot
            | IrGateKind::Cz
            | IrGateKind::Swap
    )
}
