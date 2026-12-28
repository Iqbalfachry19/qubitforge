//! Abstract Syntax Tree (AST) for the QubitForge DSL.
//!
//! The AST closely mirrors source syntax and carries [`Span`] metadata for
//! semantic analysis and diagnostics.

use crate::diagnostics::Span;

/// A qubit operand as written in source code (unvalidated index).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QubitOperand {
    pub index: usize,
    pub span: Span,
}

/// A numeric parameter attached to a gate (e.g., rotation angle in radians).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Param {
    pub value: f64,
    pub span: Span,
}

/// Gate mnemonics supported by the QubitForge DSL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AstGateKind {
    // Single-qubit Pauli & Clifford gates
    H,
    X,
    Y,
    Z,
    S,
    Sdg,
    T,
    Tdg,
    // Single-qubit parameterized rotations
    Rx,
    Ry,
    Rz,
    // Two-qubit gates
    Cnot,
    Cz,
    Swap,
}

impl AstGateKind {
    /// Parse a case-insensitive gate mnemonic.
    pub fn parse(name: &str) -> Option<Self> {
        match name.to_ascii_uppercase().as_str() {
            "H" => Some(Self::H),
            "X" => Some(Self::X),
            "Y" => Some(Self::Y),
            "Z" => Some(Self::Z),
            "S" => Some(Self::S),
            "SDG" => Some(Self::Sdg),
            "T" => Some(Self::T),
            "TDG" => Some(Self::Tdg),
            "RX" => Some(Self::Rx),
            "RY" => Some(Self::Ry),
            "RZ" => Some(Self::Rz),
            "CNOT" | "CX" => Some(Self::Cnot),
            "CZ" => Some(Self::Cz),
            "SWAP" => Some(Self::Swap),
            _ => None,
        }
    }

    pub const fn expected_qubits(self) -> usize {
        match self {
            Self::Cnot | Self::Cz | Self::Swap => 2,
            _ => 1,
        }
    }

    pub const fn expected_params(self) -> usize {
        match self {
            Self::Rx | Self::Ry | Self::Rz => 1,
            _ => 0,
        }
    }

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
}

/// Top-level statements in a QubitForge source file.
#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    /// `qubits <N>`
    QubitsDecl { count: usize, span: Span },
    /// Gate application, optionally parameterized: `H 0`, `RX(1.57) 0`, `CNOT 0 1`.
    Gate {
        kind: AstGateKind,
        params: Vec<Param>,
        operands: Vec<QubitOperand>,
        span: Span,
    },
    /// `MEASURE <q>`
    Measure { operand: QubitOperand, span: Span },
    /// `RESET <q>`
    Reset { operand: QubitOperand, span: Span },
    /// `BARRIER [q1 q2 ...]`
    Barrier {
        operands: Vec<QubitOperand>,
        span: Span,
    },
    /// `IF c[<bit>] == <0|1> <stmt>`
    If {
        clbit: usize,
        clbit_span: Span,
        value: bool,
        body: Box<Stmt>,
        span: Span,
    },
    /// `REPEAT <count> { <stmts...> }`
    Repeat {
        count: usize,
        body: Vec<Stmt>,
        span: Span,
    },
}

/// Parsed program AST.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Program {
    pub statements: Vec<Stmt>,
}
