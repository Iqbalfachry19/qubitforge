//! Bit-flip quantum repetition-code circuit generator for Stim / QIR.
//!
//! Generates a distance-`d` (odd `d >= 3`), multi-round Z-basis syndrome
//! extraction circuit protecting a logical `|0⟩_L` state against bit-flip (`X`)
//! errors:
//! - Data qubits: `0..d`
//! - Ancilla qubits: `d..(2*d - 1)`
//! - Stabilizer checks: `Z_j Z_{j+1}` for `j in 0..(d - 1)`
//! - Logical observable: `Z_{d-1}` (single data qubit parity representative)
//!
//! Note: A bit-flip repetition code detects/corrects `X` errors only, not
//! phase-flip (`Z`) errors. Full 2D surface codes are a future milestone.

use crate::ir::{ClbitId, GateOp, IrGateKind, Operation, QuantumIr, QubitId};

/// Configuration for generating a bit-flip repetition-code circuit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RepetitionCodeConfig {
    /// Code distance (must be odd and `>= 3`).
    pub distance: usize,
    /// Number of syndrome extraction rounds (`>= 1`).
    pub rounds: usize,
    /// Independent `X_ERROR` probability applied per data qubit per round.
    pub noise_p: f64,
}

impl RepetitionCodeConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.distance < 3 || self.distance % 2 == 0 {
            return Err(format!(
                "repetition-code distance must be an odd integer >= 3 (got {})",
                self.distance
            ));
        }
        if self.rounds == 0 {
            return Err("repetition-code rounds must be >= 1".to_string());
        }
        if !self.noise_p.is_finite() || !(0.0..1.0).contains(&self.noise_p) {
            return Err(format!(
                "noise probability must be in [0.0, 1.0) (got {})",
                self.noise_p
            ));
        }
        Ok(())
    }

    pub const fn num_ancillas(&self) -> usize {
        self.distance - 1
    }

    pub const fn total_qubits(&self) -> usize {
        self.distance + self.num_ancillas()
    }
}

/// Build a noiseless logical `QuantumIr` for the syndrome-extraction circuit.
pub fn build_syndrome_ir(cfg: RepetitionCodeConfig) -> Result<QuantumIr, String> {
    cfg.validate()?;
    let d = cfg.distance;
    let total = cfg.total_qubits();
    let mut ir = QuantumIr::new(total, total);
    ir.metadata.name = Some(format!("repetition_code_d{d}_r{}", cfg.rounds));

    for _round in 0..cfg.rounds {
        for j in 0..(d - 1) {
            let anc = QubitId(d + j);
            ir.ops.push(Operation::Reset {
                qubit: anc,
                span: None,
            });
            ir.ops.push(Operation::Gate(GateOp {
                kind: IrGateKind::Cnot,
                qubits: vec![QubitId(j), anc],
                params: Vec::new(),
                condition: None,
                span: None,
            }));
            ir.ops.push(Operation::Gate(GateOp {
                kind: IrGateKind::Cnot,
                qubits: vec![QubitId(j + 1), anc],
                params: Vec::new(),
                condition: None,
                span: None,
            }));
            ir.ops.push(Operation::Measure {
                qubit: anc,
                target: ClbitId(anc.index()),
                condition: None,
                span: None,
            });
        }
    }

    for i in 0..d {
        let q = QubitId(i);
        ir.ops.push(Operation::Measure {
            qubit: q,
            target: ClbitId(i),
            condition: None,
            span: None,
        });
    }

    Ok(ir)
}

/// Generate a Stim circuit string with `DETECTOR`, `OBSERVABLE_INCLUDE`, and
/// optional `X_ERROR(p)` data-qubit noise for MWPM decoding via PyMatching.
pub fn generate_stim_circuit(cfg: RepetitionCodeConfig) -> Result<String, String> {
    cfg.validate()?;
    let d = cfg.distance;
    let num_anc = cfg.num_ancillas();
    let mut out = String::new();

    out.push_str(&format!(
        "# QubitForge repetition code (Z-basis / bit-flip): d={d}, rounds={}, p={}\n",
        cfg.rounds, cfg.noise_p
    ));
    out.push_str(&format!("# Data qubits: 0..{}\n", d - 1));
    out.push_str(&format!(
        "# Ancilla qubits: {}..{}\n",
        d,
        cfg.total_qubits() - 1
    ));

    // Reset all data and ancilla qubits to |0>.
    let all_qubits: Vec<String> = (0..cfg.total_qubits()).map(|q| q.to_string()).collect();
    out.push_str(&format!("R {}\n", all_qubits.join(" ")));
    out.push_str("TICK\n");

    let data_list: Vec<String> = (0..d).map(|q| q.to_string()).collect();
    let anc_list: Vec<String> = (d..cfg.total_qubits()).map(|q| q.to_string()).collect();

    for round in 0..cfg.rounds {
        if cfg.noise_p > 0.0 {
            out.push_str(&format!("X_ERROR({}) {}\n", cfg.noise_p, data_list.join(" ")));
        }

        // Entangle data parity pairs into ancillas.
        for j in 0..num_anc {
            out.push_str(&format!("CX {} {}\n", j, d + j));
        }
        out.push_str("TICK\n");
        for j in 0..num_anc {
            out.push_str(&format!("CX {} {}\n", j + 1, d + j));
        }
        out.push_str("TICK\n");

        // Measure and reset ancillas.
        out.push_str(&format!("MR {}\n", anc_list.join(" ")));

        // Emit detectors for each stabilizer check.
        for j in 0..num_anc {
            let cur_offset = -(num_anc as isize - j as isize);
            if round == 0 {
                out.push_str(&format!("DETECTOR rec[{cur_offset}]\n"));
            } else {
                let prev_offset = cur_offset - num_anc as isize;
                out.push_str(&format!("DETECTOR rec[{cur_offset}] rec[{prev_offset}]\n"));
            }
        }
        out.push_str("TICK\n");
    }

    // Final data-qubit readout.
    out.push_str(&format!("M {}\n", data_list.join(" ")));

    // Compare final data parities against the last ancilla round.
    for j in 0..num_anc {
        let d0 = -(d as isize - j as isize);
        let d1 = d0 + 1;
        let last_anc = -(d as isize + num_anc as isize - j as isize);
        out.push_str(&format!("DETECTOR rec[{d0}] rec[{d1}] rec[{last_anc}]\n"));
    }

    // Logical Z observable on the last data qubit.
    out.push_str("OBSERVABLE_INCLUDE(0) rec[-1]\n");

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_even_or_small_distance() {
        assert!(generate_stim_circuit(RepetitionCodeConfig {
            distance: 2,
            rounds: 2,
            noise_p: 0.01,
        })
        .is_err());
        assert!(generate_stim_circuit(RepetitionCodeConfig {
            distance: 4,
            rounds: 2,
            noise_p: 0.01,
        })
        .is_err());
    }

    #[test]
    fn generates_expected_detector_and_observable_counts() {
        let stim = generate_stim_circuit(RepetitionCodeConfig {
            distance: 3,
            rounds: 3,
            noise_p: 0.02,
        })
        .unwrap();
        let detector_count = stim.lines().filter(|l| l.starts_with("DETECTOR ")).count();
        // 2 checks * (3 rounds + 1 final data-parity layer) = 8 detectors.
        assert_eq!(detector_count, 8);
        assert!(stim.contains("OBSERVABLE_INCLUDE(0) rec[-1]"));
        assert!(stim.contains("X_ERROR(0.02) 0 1 2"));
    }

    #[test]
    fn builds_valid_noiseless_ir() {
        let ir = build_syndrome_ir(RepetitionCodeConfig {
            distance: 3,
            rounds: 2,
            noise_p: 0.0,
        })
        .unwrap();
        assert_eq!(ir.num_qubits, 5);
        assert_eq!(ir.stats().two_qubit_gates, 8); // 2 rounds * 2 checks * 2 CNOTs
        assert_eq!(ir.stats().measurement_count, 7); // 4 ancilla + 3 data
    }
}
