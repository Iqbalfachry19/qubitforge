//! Typed Quantum Intermediate Representation (QIR / QuantumIr).
//!
//! Separates logical quantum operations from physical hardware constraints.
//! Uses distinct newtype wrappers for [`QubitId`] and [`ClbitId`] so qubit and
//! classical-bit indices cannot be accidentally conflated.

use crate::diagnostics::Span;
use std::collections::BTreeSet;
use std::fmt;

/// Strongly typed logical qubit identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QubitId(pub usize);

impl QubitId {
    pub const fn index(self) -> usize {
        self.0
    }
}

impl fmt::Display for QubitId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "q[{}]", self.0)
    }
}

/// Strongly typed classical bit identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ClbitId(pub usize);

impl ClbitId {
    pub const fn index(self) -> usize {
        self.0
    }
}

impl fmt::Display for ClbitId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "c[{}]", self.0)
    }
}

/// Logical gate kinds in the Quantum IR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IrGateKind {
    H,
    X,
    Y,
    Z,
    S,
    Sdg,
    T,
    Tdg,
    Rx,
    Ry,
    Rz,
    Cnot,
    Cz,
    Swap,
}

impl IrGateKind {
    pub const fn name(self) -> &'static str {
        match self {
            Self::H => "H",
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
            Self::S => "S",
            Self::Sdg => "SDG",
            Self::T => "T",
            Self::Tdg => "TDG",
            Self::Rx => "RX",
            Self::Ry => "RY",
            Self::Rz => "RZ",
            Self::Cnot => "CNOT",
            Self::Cz => "CZ",
            Self::Swap => "SWAP",
        }
    }

    pub const fn arity(self) -> usize {
        match self {
            Self::Cnot | Self::Cz | Self::Swap => 2,
            _ => 1,
        }
    }

    pub const fn is_two_qubit(self) -> bool {
        self.arity() == 2
    }

    pub const fn is_parameterized(self) -> bool {
        matches!(self, Self::Rx | Self::Ry | Self::Rz)
    }

    /// Returns `true` if `G · G = I` (involutory gate).
    pub const fn is_self_inverse(self) -> bool {
        matches!(
            self,
            Self::H | Self::X | Self::Y | Self::Z | Self::Cnot | Self::Cz | Self::Swap
        )
    }

    /// Returns the exact inverse gate kind for non-parameterized gates.
    pub const fn inverse(self) -> Self {
        match self {
            Self::S => Self::Sdg,
            Self::Sdg => Self::S,
            Self::T => Self::Tdg,
            Self::Tdg => Self::T,
            other => other,
        }
    }
}

/// Classical feed-forward condition (`if clbit == value`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClassicalCondition {
    pub clbit: ClbitId,
    pub value: bool,
}

/// A logical quantum gate operation.
#[derive(Debug, Clone, PartialEq)]
pub struct GateOp {
    pub kind: IrGateKind,
    pub qubits: Vec<QubitId>,
    pub params: Vec<f64>,
    pub condition: Option<ClassicalCondition>,
    pub span: Option<Span>,
}

/// A single instruction in the Quantum IR.
#[derive(Debug, Clone, PartialEq)]
pub enum Operation {
    Gate(GateOp),
    Measure {
        qubit: QubitId,
        target: ClbitId,
        condition: Option<ClassicalCondition>,
        span: Option<Span>,
    },
    Reset {
        qubit: QubitId,
        span: Option<Span>,
    },
    Barrier {
        qubits: Vec<QubitId>,
        span: Option<Span>,
    },
}

impl Operation {
    /// Returns all logical qubits touched by this operation.
    pub fn qubits(&self) -> &[QubitId] {
        match self {
            Operation::Gate(g) => &g.qubits,
            Operation::Measure { qubit, .. } | Operation::Reset { qubit, .. } => {
                std::slice::from_ref(qubit)
            }
            Operation::Barrier { qubits, .. } => qubits,
        }
    }

    /// Returns the optional classical bit dependency of this operation.
    pub fn condition(&self) -> Option<ClassicalCondition> {
        match self {
            Operation::Gate(g) => g.condition,
            Operation::Measure { condition, .. } => *condition,
            Operation::Reset { .. } | Operation::Barrier { .. } => None,
        }
    }

    pub fn span(&self) -> Option<Span> {
        match self {
            Operation::Gate(g) => g.span,
            Operation::Measure { span, .. }
            | Operation::Reset { span, .. }
            | Operation::Barrier { span, .. } => *span,
        }
    }
}

/// Logical connectivity constraint between qubits (hardware-independent).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Connectivity {
    /// Any pair of logical qubits may interact (default prior to mapping).
    #[default]
    AllToAll,
    /// Explicit undirected coupling edges between logical qubits.
    CouplingMap(BTreeSet<(QubitId, QubitId)>),
}

/// Circuit-level metadata attached to the IR.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CircuitMetadata {
    pub name: Option<String>,
    pub connectivity: Connectivity,
    pub notes: Vec<String>,
}

/// Summary metrics for benchmarking and optimization reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CircuitStats {
    pub qubits: usize,
    pub clbits: usize,
    pub total_ops: usize,
    pub gate_count: usize,
    pub single_qubit_gates: usize,
    pub two_qubit_gates: usize,
    pub measurement_count: usize,
    pub reset_count: usize,
    pub barrier_count: usize,
    pub depth: usize,
}

/// The central Quantum Intermediate Representation.
#[derive(Debug, Clone, PartialEq)]
pub struct QuantumIr {
    pub num_qubits: usize,
    pub num_clbits: usize,
    pub ops: Vec<Operation>,
    pub metadata: CircuitMetadata,
}

impl QuantumIr {
    pub fn new(num_qubits: usize, num_clbits: usize) -> Self {
        Self {
            num_qubits,
            num_clbits,
            ops: Vec::new(),
            metadata: CircuitMetadata::default(),
        }
    }

    /// Compute structural metrics and ASAP circuit depth respecting qubit
    /// data dependencies, measurements, resets, and barriers.
    pub fn stats(&self) -> CircuitStats {
        let mut stats = CircuitStats {
            qubits: self.num_qubits,
            clbits: self.num_clbits,
            total_ops: self.ops.len(),
            ..Default::default()
        };

        let mut layer = vec![0usize; self.num_qubits];
        let mut clbit_layer = vec![0usize; self.num_clbits];

        for op in &self.ops {
            let mut start = 0usize;
            for &q in op.qubits() {
                if q.0 < layer.len() {
                    start = start.max(layer[q.0]);
                }
            }
            if let Some(cond) = op.condition() {
                if cond.clbit.0 < clbit_layer.len() {
                    start = start.max(clbit_layer[cond.clbit.0]);
                }
            }

            let advances_depth = match op {
                Operation::Gate(g) => {
                    stats.gate_count += 1;
                    if g.kind.is_two_qubit() {
                        stats.two_qubit_gates += 1;
                    } else {
                        stats.single_qubit_gates += 1;
                    }
                    true
                }
                Operation::Measure { target, .. } => {
                    stats.measurement_count += 1;
                    if target.0 < clbit_layer.len() {
                        clbit_layer[target.0] = start + 1;
                    }
                    true
                }
                Operation::Reset { .. } => {
                    stats.reset_count += 1;
                    true
                }
                Operation::Barrier { .. } => {
                    stats.barrier_count += 1;
                    false
                }
            };

            let end = if advances_depth { start + 1 } else { start };
            for &q in op.qubits() {
                if q.0 < layer.len() {
                    layer[q.0] = end;
                }
            }
        }

        stats.depth = layer.into_iter().max().unwrap_or(0);
        stats
    }

    /// Return the unique logical two-qubit interactions present in the circuit.
    pub fn two_qubit_interactions(&self) -> BTreeSet<(QubitId, QubitId)> {
        let mut edges = BTreeSet::new();
        for op in &self.ops {
            if let Operation::Gate(g) = op {
                if g.qubits.len() == 2 {
                    let a = g.qubits[0];
                    let b = g.qubits[1];
                    let pair = if a <= b { (a, b) } else { (b, a) };
                    edges.insert(pair);
                }
            }
        }
        edges
    }
}
