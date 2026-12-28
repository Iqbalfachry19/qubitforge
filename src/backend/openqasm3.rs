//! OpenQASM 3.0 code generator.
//!
//! Emits deterministic OpenQASM 3.0 text using `stdgates.inc`, typed
//! `qubit[N]` / `bit[M]` declarations, `c[i] = measure q[i];` assignment
//! syntax, and single-bit classical feed-forward `if (c[i] == b) ...`.

use crate::backend::Backend;
use crate::ir::{IrGateKind, Operation, QuantumIr};

/// Backend emitting OpenQASM 3.0 programs.
#[derive(Debug, Default)]
pub struct OpenQasm3Backend;

impl Backend for OpenQasm3Backend {
    fn name(&self) -> &'static str {
        "openqasm3"
    }

    fn emit(&self, ir: &QuantumIr) -> Result<String, String> {
        let mut out = String::new();
        out.push_str("OPENQASM 3.0;\n");
        out.push_str("include \"stdgates.inc\";\n");
        out.push_str(&format!("qubit[{}] q;\n", ir.num_qubits));
        if ir.num_clbits > 0 {
            out.push_str(&format!("bit[{}] c;\n", ir.num_clbits));
        }

        for op in &ir.ops {
            match op {
                Operation::Gate(g) => {
                    let prefix = match g.condition {
                        Some(cond) => {
                            let val = u8::from(cond.value);
                            format!("if ({} == {val}) ", cond.clbit)
                        }
                        None => String::new(),
                    };
                    let body = match g.kind {
                        IrGateKind::H => format!("h {};", g.qubits[0]),
                        IrGateKind::X => format!("x {};", g.qubits[0]),
                        IrGateKind::Y => format!("y {};", g.qubits[0]),
                        IrGateKind::Z => format!("z {};", g.qubits[0]),
                        IrGateKind::S => format!("s {};", g.qubits[0]),
                        IrGateKind::Sdg => format!("sdg {};", g.qubits[0]),
                        IrGateKind::T => format!("t {};", g.qubits[0]),
                        IrGateKind::Tdg => format!("tdg {};", g.qubits[0]),
                        IrGateKind::Rx => {
                            format!("rx({}) {};", format_angle(g.params[0]), g.qubits[0])
                        }
                        IrGateKind::Ry => {
                            format!("ry({}) {};", format_angle(g.params[0]), g.qubits[0])
                        }
                        IrGateKind::Rz => {
                            format!("rz({}) {};", format_angle(g.params[0]), g.qubits[0])
                        }
                        IrGateKind::Cnot => format!("cx {}, {};", g.qubits[0], g.qubits[1]),
                        IrGateKind::Cz => format!("cz {}, {};", g.qubits[0], g.qubits[1]),
                        IrGateKind::Swap => format!("swap {}, {};", g.qubits[0], g.qubits[1]),
                    };
                    out.push_str(&format!("{prefix}{body}\n"));
                }
                Operation::Measure {
                    qubit,
                    target,
                    condition,
                    ..
                } => {
                    let prefix = match condition {
                        Some(cond) => {
                            let val = u8::from(cond.value);
                            format!("if ({} == {val}) ", cond.clbit)
                        }
                        None => String::new(),
                    };
                    out.push_str(&format!("{prefix}{target} = measure {qubit};\n"));
                }
                Operation::Reset { qubit, .. } => {
                    out.push_str(&format!("reset {qubit};\n"));
                }
                Operation::Barrier { qubits, .. } => {
                    let list: Vec<String> = qubits.iter().map(|q| q.to_string()).collect();
                    out.push_str(&format!("barrier {};\n", list.join(", ")));
                }
            }
        }

        Ok(out)
    }
}

fn format_angle(theta: f64) -> String {
    let clean = if theta.abs() < 1e-15 { 0.0 } else { theta };
    let s = format!("{clean:.12}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Convenience helper emitting OpenQASM 3.0 from a [`QuantumIr`].
pub fn emit(ir: &QuantumIr) -> Result<String, String> {
    OpenQasm3Backend.emit(ir)
}
