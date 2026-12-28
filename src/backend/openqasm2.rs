//! OpenQASM 2.0 code generator.
//!
//! Emits deterministic OpenQASM 2.0 text conforming to the standard `qelib1.inc`
//! gate set.

use crate::backend::Backend;
use crate::ir::{IrGateKind, Operation, QuantumIr};

/// Backend emitting OpenQASM 2.0 programs.
#[derive(Debug, Default)]
pub struct OpenQasm2Backend;

impl Backend for OpenQasm2Backend {
    fn name(&self) -> &'static str {
        "openqasm2"
    }

    fn emit(&self, ir: &QuantumIr) -> Result<String, String> {
        let mut out = String::new();
        out.push_str("OPENQASM 2.0;\n");
        out.push_str("include \"qelib1.inc\";\n");
        out.push_str(&format!("qreg q[{}];\n", ir.num_qubits));
        if ir.num_clbits > 0 {
            out.push_str(&format!("creg c[{}];\n", ir.num_clbits));
        }

        for op in &ir.ops {
            match op {
                Operation::Gate(g) => {
                    if let Some(cond) = g.condition {
                        return Err(format!(
                            "OpenQASM 2.0 backend does not yet emit per-bit condition on {}",
                            cond.clbit
                        ));
                    }
                    let line = match g.kind {
                        IrGateKind::H => format!("h {};\n", g.qubits[0]),
                        IrGateKind::X => format!("x {};\n", g.qubits[0]),
                        IrGateKind::Y => format!("y {};\n", g.qubits[0]),
                        IrGateKind::Z => format!("z {};\n", g.qubits[0]),
                        IrGateKind::S => format!("s {};\n", g.qubits[0]),
                        IrGateKind::Sdg => format!("sdg {};\n", g.qubits[0]),
                        IrGateKind::T => format!("t {};\n", g.qubits[0]),
                        IrGateKind::Tdg => format!("tdg {};\n", g.qubits[0]),
                        IrGateKind::Rx => format!("rx({}) {};\n", format_angle(g.params[0]), g.qubits[0]),
                        IrGateKind::Ry => format!("ry({}) {};\n", format_angle(g.params[0]), g.qubits[0]),
                        IrGateKind::Rz => format!("rz({}) {};\n", format_angle(g.params[0]), g.qubits[0]),
                        IrGateKind::Cnot => format!("cx {},{};\n", g.qubits[0], g.qubits[1]),
                        IrGateKind::Cz => format!("cz {},{};\n", g.qubits[0], g.qubits[1]),
                        IrGateKind::Swap => format!("swap {},{};\n", g.qubits[0], g.qubits[1]),
                    };
                    out.push_str(&line);
                }
                Operation::Measure { qubit, target, .. } => {
                    out.push_str(&format!("measure {qubit} -> {target};\n"));
                }
                Operation::Reset { qubit, .. } => {
                    out.push_str(&format!("reset {qubit};\n"));
                }
                Operation::Barrier { qubits, .. } => {
                    let list: Vec<String> = qubits.iter().map(|q| q.to_string()).collect();
                    out.push_str(&format!("barrier {};\n", list.join(",")));
                }
            }
        }

        Ok(out)
    }
}

/// Format a floating-point rotation angle deterministically without `-0`.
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

/// Convenience helper emitting OpenQASM 2.0 from a [`QuantumIr`].
pub fn emit(ir: &QuantumIr) -> Result<String, String> {
    OpenQasm2Backend.emit(ir)
}
