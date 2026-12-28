//! Simulation & equivalence verification subsystem.
//!
//! # Scope and Honesty Notice
//! This module currently provides a small, pure-Rust exact statevector
//! simulator intended strictly for **unitary equivalence testing** of small
//! circuits (capped at [`MAX_VERIFICATION_QUBITS`]). It is NOT a scalable
//! general-purpose simulator and NOT a stabilizer simulator.
//!
//! Future milestones will add a dedicated Stim export and Python/PyMatching
//! interoperability layer for stabilizer circuits and QEC logical error-rate
//! experiments.

use crate::ir::{IrGateKind, Operation, QuantumIr};
use std::f64::consts::FRAC_1_SQRT_2;

/// Maximum qubit count permitted by the built-in equivalence verifier.
pub const MAX_VERIFICATION_QUBITS: usize = 8;

/// Minimal complex number (`re + i * im`) to keep zero external dependencies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    pub const ZERO: Self = Self { re: 0.0, im: 0.0 };
    pub const ONE: Self = Self { re: 1.0, im: 0.0 };
    pub const I: Self = Self { re: 0.0, im: 1.0 };

    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    pub fn conj(self) -> Self {
        Self::new(self.re, -self.im)
    }

    pub fn add(self, rhs: Self) -> Self {
        Self::new(self.re + rhs.re, self.im + rhs.im)
    }

    pub fn sub(self, rhs: Self) -> Self {
        Self::new(self.re - rhs.re, self.im - rhs.im)
    }

    pub fn mul(self, rhs: Self) -> Self {
        Self::new(
            self.re * rhs.re - self.im * rhs.im,
            self.re * rhs.im + self.im * rhs.re,
        )
    }

    pub fn scale(self, s: f64) -> Self {
        Self::new(self.re * s, self.im * s)
    }

    pub fn norm_sq(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    pub fn exp_i(theta: f64) -> Self {
        Self::new(theta.cos(), theta.sin())
    }
}

/// Errors returned when a circuit cannot be simulated by the equivalence helper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimError {
    TooManyQubits { requested: usize, max: usize },
    NonUnitaryOperation(&'static str),
}

/// Simulate the unitary part of a small [`QuantumIr`] starting from `|0...0>`.
///
/// Rejects circuits with more than [`MAX_VERIFICATION_QUBITS`] qubits and any
/// non-unitary operation (`MEASURE`, `RESET`). `BARRIER` is treated as a no-op.
pub fn simulate_unitary(ir: &QuantumIr) -> Result<Vec<Complex>, SimError> {
    if ir.num_qubits > MAX_VERIFICATION_QUBITS {
        return Err(SimError::TooManyQubits {
            requested: ir.num_qubits,
            max: MAX_VERIFICATION_QUBITS,
        });
    }

    let dim = 1usize << ir.num_qubits;
    let mut state = vec![Complex::ZERO; dim];
    state[0] = Complex::ONE;

    for op in &ir.ops {
        match op {
            Operation::Barrier { .. } => {}
            Operation::Measure { .. } => return Err(SimError::NonUnitaryOperation("MEASURE")),
            Operation::Reset { .. } => return Err(SimError::NonUnitaryOperation("RESET")),
            Operation::Gate(g) => match g.kind {
                IrGateKind::H => apply_1q(
                    &mut state,
                    g.qubits[0].index(),
                    [
                        [
                            Complex::new(FRAC_1_SQRT_2, 0.0),
                            Complex::new(FRAC_1_SQRT_2, 0.0),
                        ],
                        [
                            Complex::new(FRAC_1_SQRT_2, 0.0),
                            Complex::new(-FRAC_1_SQRT_2, 0.0),
                        ],
                    ],
                ),
                IrGateKind::X => apply_1q(
                    &mut state,
                    g.qubits[0].index(),
                    [[Complex::ZERO, Complex::ONE], [Complex::ONE, Complex::ZERO]],
                ),
                IrGateKind::Y => apply_1q(
                    &mut state,
                    g.qubits[0].index(),
                    [
                        [Complex::ZERO, Complex::new(0.0, -1.0)],
                        [Complex::I, Complex::ZERO],
                    ],
                ),
                IrGateKind::Z => apply_1q(
                    &mut state,
                    g.qubits[0].index(),
                    [
                        [Complex::ONE, Complex::ZERO],
                        [Complex::ZERO, Complex::new(-1.0, 0.0)],
                    ],
                ),
                IrGateKind::S => apply_1q(
                    &mut state,
                    g.qubits[0].index(),
                    [[Complex::ONE, Complex::ZERO], [Complex::ZERO, Complex::I]],
                ),
                IrGateKind::Sdg => apply_1q(
                    &mut state,
                    g.qubits[0].index(),
                    [
                        [Complex::ONE, Complex::ZERO],
                        [Complex::ZERO, Complex::new(0.0, -1.0)],
                    ],
                ),
                IrGateKind::T => apply_1q(
                    &mut state,
                    g.qubits[0].index(),
                    [
                        [Complex::ONE, Complex::ZERO],
                        [Complex::ZERO, Complex::exp_i(std::f64::consts::FRAC_PI_4)],
                    ],
                ),
                IrGateKind::Tdg => apply_1q(
                    &mut state,
                    g.qubits[0].index(),
                    [
                        [Complex::ONE, Complex::ZERO],
                        [Complex::ZERO, Complex::exp_i(-std::f64::consts::FRAC_PI_4)],
                    ],
                ),
                IrGateKind::Rx => {
                    let t = g.params[0] / 2.0;
                    let c = Complex::new(t.cos(), 0.0);
                    let s = Complex::new(0.0, -t.sin());
                    apply_1q(&mut state, g.qubits[0].index(), [[c, s], [s, c]]);
                }
                IrGateKind::Ry => {
                    let t = g.params[0] / 2.0;
                    let c = Complex::new(t.cos(), 0.0);
                    let s = Complex::new(t.sin(), 0.0);
                    apply_1q(&mut state, g.qubits[0].index(), [[c, s.scale(-1.0)], [s, c]]);
                }
                IrGateKind::Rz => {
                    let t = g.params[0] / 2.0;
                    apply_1q(
                        &mut state,
                        g.qubits[0].index(),
                        [
                            [Complex::exp_i(-t), Complex::ZERO],
                            [Complex::ZERO, Complex::exp_i(t)],
                        ],
                    );
                }
                IrGateKind::Cnot => apply_cnot(&mut state, g.qubits[0].index(), g.qubits[1].index()),
                IrGateKind::Cz => apply_cz(&mut state, g.qubits[0].index(), g.qubits[1].index()),
                IrGateKind::Swap => apply_swap(&mut state, g.qubits[0].index(), g.qubits[1].index()),
            },
        }
    }

    Ok(state)
}

/// Returns `true` if two statevectors are equal up to a global phase `e^{iφ}`
/// (i.e., `|⟨ψ|φ⟩| ≈ 1` for normalized states).
pub fn states_equivalent_up_to_global_phase(a: &[Complex], b: &[Complex], tol: f64) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut inner = Complex::ZERO;
    for (&x, &y) in a.iter().zip(b.iter()) {
        inner = inner.add(x.conj().mul(y));
    }
    (inner.norm_sq().sqrt() - 1.0).abs() <= tol
}

fn apply_1q(state: &mut [Complex], qubit: usize, m: [[Complex; 2]; 2]) {
    let bit = 1usize << qubit;
    for i in 0..state.len() {
        if (i & bit) == 0 {
            let j = i | bit;
            let a = state[i];
            let b = state[j];
            state[i] = m[0][0].mul(a).add(m[0][1].mul(b));
            state[j] = m[1][0].mul(a).add(m[1][1].mul(b));
        }
    }
}

fn apply_cnot(state: &mut [Complex], control: usize, target: usize) {
    let cbit = 1usize << control;
    let tbit = 1usize << target;
    for i in 0..state.len() {
        if (i & cbit) != 0 && (i & tbit) == 0 {
            state.swap(i, i | tbit);
        }
    }
}

fn apply_cz(state: &mut [Complex], a: usize, b: usize) {
    let mask = (1usize << a) | (1usize << b);
    for (i, amp) in state.iter_mut().enumerate() {
        if (i & mask) == mask {
            *amp = amp.scale(-1.0);
        }
    }
}

fn apply_swap(state: &mut [Complex], a: usize, b: usize) {
    let abit = 1usize << a;
    let bbit = 1usize << b;
    for i in 0..state.len() {
        if (i & abit) != 0 && (i & bbit) == 0 {
            let j = (i ^ abit) | bbit;
            state.swap(i, j);
        }
    }
}
