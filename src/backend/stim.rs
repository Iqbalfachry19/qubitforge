//! Stim circuit export backend (Clifford / stabilizer subset only).
//!
//! # Honesty & Scope Notice
//! Stim is a **stabilizer circuit simulator**. It can efficiently simulate
//! Clifford gates (`H`, `X`, `Y`, `Z`, `S`, `S_DAG`, `CX`, `CZ`, `SWAP`),
//! Pauli-basis measurements (`M`), resets (`R`), and noise channels. It
//! **cannot** simulate arbitrary non-Clifford circuits (`T`, `TDG`, `RX`,
//! `RY`, `RZ` at non-Clifford angles). This backend therefore rejects any
//! unsupported non-Clifford gate explicitly.

use crate::backend::Backend;
use crate::ir::{IrGateKind, Operation, QuantumIr};

/// Backend emitting Stim circuit syntax for stabilizer circuits.
#[derive(Debug, Default)]
pub struct StimBackend;

impl Backend for StimBackend {
    fn name(&self) -> &'static str {
        "stim"
    }

    fn emit(&self, ir: &QuantumIr) -> Result<String, String> {
        let mut out = String::new();
        out.push_str("# Exported by QubitForge (Stim stabilizer backend)\n");

        for op in &ir.ops {
            match op {
                Operation::Gate(g) => {
                    if let Some(cond) = g.condition {
                        return Err(format!(
                            "Stim backend does not yet support classical IF condition on {} (use openqasm3 backend)",
                            cond.clbit
                        ));
                    }
                    let line = match g.kind {
                        IrGateKind::H => format!("H {}\n", g.qubits[0].index()),
                        IrGateKind::X => format!("X {}\n", g.qubits[0].index()),
                        IrGateKind::Y => format!("Y {}\n", g.qubits[0].index()),
                        IrGateKind::Z => format!("Z {}\n", g.qubits[0].index()),
                        IrGateKind::S => format!("S {}\n", g.qubits[0].index()),
                        IrGateKind::Sdg => format!("S_DAG {}\n", g.qubits[0].index()),
                        IrGateKind::Cnot => {
                            format!("CX {} {}\n", g.qubits[0].index(), g.qubits[1].index())
                        }
                        IrGateKind::Cz => {
                            format!("CZ {} {}\n", g.qubits[0].index(), g.qubits[1].index())
                        }
                        IrGateKind::Swap => {
                            format!("SWAP {} {}\n", g.qubits[0].index(), g.qubits[1].index())
                        }
                        non_clifford => {
                            return Err(format!(
                                "gate {} is not supported by the Stim stabilizer backend (Stim only simulates Clifford circuits)",
                                non_clifford.name()
                            ));
                        }
                    };
                    out.push_str(&line);
                }
                Operation::Measure {
                    qubit, condition, ..
                } => {
                    if condition.is_some() {
                        return Err(
                            "Stim backend does not yet support conditional MEASURE inside IF"
                                .to_string(),
                        );
                    }
                    out.push_str(&format!("M {}\n", qubit.index()));
                }
                Operation::Reset { qubit, .. } => {
                    out.push_str(&format!("R {}\n", qubit.index()));
                }
                Operation::Barrier { .. } => {
                    out.push_str("TICK\n");
                }
            }
        }

        Ok(out)
    }
}

/// Convenience helper emitting Stim circuit text from a [`QuantumIr`].
pub fn emit(ir: &QuantumIr) -> Result<String, String> {
    StimBackend.emit(ir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer, parser, semantic};

    fn to_stim(src: &str) -> Result<String, String> {
        let tokens = lexer::lex(src).unwrap();
        let ast = parser::parse(&tokens).unwrap();
        let sem = semantic::analyze(&ast).unwrap();
        emit(&sem.ir)
    }

    #[test]
    fn emits_clifford_bell_circuit() {
        let stim = to_stim("qubits 2\nH 0\nCNOT 0 1\nBARRIER\nMEASURE 0\nMEASURE 1\n").unwrap();
        assert!(stim.contains("H 0\n"));
        assert!(stim.contains("CX 0 1\n"));
        assert!(stim.contains("TICK\n"));
        assert!(stim.contains("M 0\n"));
        assert!(stim.contains("M 1\n"));
    }

    #[test]
    fn rejects_non_clifford_t_gate() {
        let err = to_stim("qubits 1\nT 0\n").unwrap_err();
        assert!(err.contains("Clifford"));
    }

    #[test]
    fn rejects_parameterized_rx_gate() {
        let err = to_stim("qubits 1\nRX(0.5) 0\n").unwrap_err();
        assert!(err.contains("Clifford"));
    }

    #[test]
    fn rejects_classical_if_condition() {
        let err = to_stim("qubits 2\nMEASURE 0\nIF c[0] == 1 X 1\n").unwrap_err();
        assert!(err.contains("classical IF"));
    }
}
