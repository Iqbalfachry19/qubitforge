//! Rotated planar surface-code stabilizer definition and Stim circuit generator.
//!
//! Geometry for odd code distance `d >= 3`:
//! - Data qubits sit on `(r, c)` for `r in 0..d, c in 0..d` (`d²` total),
//!   indexed as `r * d + c`.
//! - Stabilizer checks sit on corners `(sr, sc)` for `sr in 0..=d, sc in 0..=d`:
//!   - Interior corners (`1 <= sr < d, 1 <= sc < d`): weight-4 checks.
//!     - `(sr + sc) % 2 == 0` -> Z-stabilizer
//!     - `(sr + sc) % 2 == 1` -> X-stabilizer
//!   - Top/bottom boundaries (`sr == 0` or `sr == d`): weight-2 X-stabilizers.
//!   - Left/right boundaries (`sc == 0` or `sc == d`): weight-2 Z-stabilizers.
//! - Logical `Z_L`: top row `{0, 1, ..., d - 1}`.
//! - Logical `X_L`: left column `{0, d, 2*d, ..., (d - 1) * d}`.
//!
//! Commutation of all `(Z_i, X_j)` stabilizer pairs and logical operators is
//! verified by unit tests for `d = 3, 5, 7`.

/// Noise model applied to the generated rotated surface-code Stim circuit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NoiseModel {
    /// Single-qubit `DEPOLARIZE1(p)` on data qubits at the start of each round.
    #[default]
    DataOnly,
    /// Circuit-level depolarizing noise: `DEPOLARIZE1(p)` on data/1Q gates,
    /// `DEPOLARIZE2(p)` after every `CX`, and `X_ERROR(p)` on reset & readout.
    CircuitLevel,
}

impl NoiseModel {
    pub fn parse(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "data" | "data-only" | "data_only" => Some(Self::DataOnly),
            "circuit" | "circuit-level" | "circuit_level" => Some(Self::CircuitLevel),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DataOnly => "data",
            Self::CircuitLevel => "circuit",
        }
    }
}

/// CNOT scheduling strategy for rotated surface-code stabilizer extraction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CnotOrder {
    /// Emit each stabilizer's CNOTs sequentially inside a single `TICK` block.
    #[default]
    Sequential,
    /// Emit 4 synchronized `TICK`-separated CNOT layers using perpendicular
    /// N/Z-order schedules (Z-checks: NW, SW, NE, SE; X-checks: NW, NE, SW, SE)
    /// to reduce hook-error alignment with logical operators.
    Scheduled,
}

impl CnotOrder {
    pub fn parse(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "sequential" | "seq" => Some(Self::Sequential),
            "scheduled" | "hook-opt" | "hook_opt" => Some(Self::Scheduled),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sequential => "sequential",
            Self::Scheduled => "scheduled",
        }
    }
}

/// Configuration for a rotated planar surface-code memory-Z experiment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceCodeConfig {
    /// Odd code distance `>= 3`.
    pub distance: usize,
    /// Number of syndrome extraction rounds `>= 1`.
    pub rounds: usize,
    /// Physical error probability applied according to `noise_model`.
    pub noise_p: f64,
    /// Noise model (`DataOnly` or `CircuitLevel`).
    pub noise_model: NoiseModel,
    /// CNOT ordering strategy (`Sequential` or `Scheduled`).
    pub cnot_order: CnotOrder,
}

impl SurfaceCodeConfig {
    pub fn validate(&self) -> Result<(), String> {
        if self.distance < 3 || self.distance % 2 == 0 {
            return Err(format!(
                "surface-code distance must be an odd integer >= 3 (got {})",
                self.distance
            ));
        }
        if self.rounds == 0 {
            return Err("surface-code rounds must be >= 1".to_string());
        }
        if !self.noise_p.is_finite() || !(0.0..1.0).contains(&self.noise_p) {
            return Err(format!(
                "noise probability must be in [0.0, 1.0) (got {})",
                self.noise_p
            ));
        }
        Ok(())
    }
}

/// Stabilizer check definition listing the data qubits in its support and its
/// corner coordinates `(sr, sc)` for layer-scheduled CNOT ordering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StabilizerCheck {
    pub is_x: bool,
    pub sr: usize,
    pub sc: usize,
    pub support: Vec<usize>,
}

/// Structural layout of a distance-`d` rotated surface code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SurfaceCodeLayout {
    pub distance: usize,
    pub num_data: usize,
    pub z_checks: Vec<StabilizerCheck>,
    pub x_checks: Vec<StabilizerCheck>,
    pub logical_z: Vec<usize>,
    pub logical_x: Vec<usize>,
}

impl SurfaceCodeLayout {
    pub fn new(distance: usize) -> Result<Self, String> {
        if distance < 3 || distance % 2 == 0 {
            return Err(format!(
                "surface-code distance must be an odd integer >= 3 (got {distance})"
            ));
        }
        let d = distance;
        let idx = |r: usize, c: usize| r * d + c;

        let mut z_checks = Vec::new();
        let mut x_checks = Vec::new();

        let corner_support = |sr: usize, sc: usize| -> Vec<usize> {
            let mut sup = Vec::with_capacity(4);
            for dr in [0usize, 1] {
                for dc in [0usize, 1] {
                    if sr + dr >= 1 && sr + dr <= d && sc + dc >= 1 && sc + dc <= d {
                        sup.push(idx(sr + dr - 1, sc + dc - 1));
                    }
                }
            }
            sup
        };

        for sr in 0..=d {
            for sc in 0..=d {
                let interior = sr >= 1 && sr < d && sc >= 1 && sc < d;
                if interior {
                    let support = corner_support(sr, sc);
                    if (sr + sc) % 2 == 0 {
                        z_checks.push(StabilizerCheck {
                            is_x: false,
                            sr,
                            sc,
                            support,
                        });
                    } else {
                        x_checks.push(StabilizerCheck {
                            is_x: true,
                            sr,
                            sc,
                            support,
                        });
                    }
                } else if (sr == 0 || sr == d) && sc >= 1 && sc < d && (sr + sc) % 2 == 1 {
                    let support = corner_support(sr, sc);
                    if support.len() == 2 {
                        x_checks.push(StabilizerCheck {
                            is_x: true,
                            sr,
                            sc,
                            support,
                        });
                    }
                } else if (sc == 0 || sc == d) && sr >= 1 && sr < d && (sr + sc) % 2 == 0 {
                    let support = corner_support(sr, sc);
                    if support.len() == 2 {
                        z_checks.push(StabilizerCheck {
                            is_x: false,
                            sr,
                            sc,
                            support,
                        });
                    }
                }
            }
        }

        let logical_z: Vec<usize> = (0..d).map(|c| idx(0, c)).collect();
        let logical_x: Vec<usize> = (0..d).map(|r| idx(r, 0)).collect();

        Ok(Self {
            distance: d,
            num_data: d * d,
            z_checks,
            x_checks,
            logical_z,
            logical_x,
        })
    }

    pub fn num_ancillas(&self) -> usize {
        self.z_checks.len() + self.x_checks.len()
    }

    pub fn total_qubits(&self) -> usize {
        self.num_data + self.num_ancillas()
    }
}

/// Generate a Stim memory-Z rotated surface-code circuit with `DETECTOR` and
/// `OBSERVABLE_INCLUDE(0)` annotations.
pub fn generate_stim_circuit(cfg: SurfaceCodeConfig) -> Result<String, String> {
    cfg.validate()?;
    let layout = SurfaceCodeLayout::new(cfg.distance)?;
    let num_data = layout.num_data;
    let num_z = layout.z_checks.len();
    let num_x = layout.x_checks.len();
    let num_anc = num_z + num_x;
    let total = layout.total_qubits();

    let mut out = String::new();
    out.push_str(&format!(
        "# QubitForge rotated surface code (memory-Z): d={}, rounds={}, p={}, noise_model={}, cnot_order={}\n",
        cfg.distance,
        cfg.rounds,
        cfg.noise_p,
        cfg.noise_model.as_str(),
        cfg.cnot_order.as_str()
    ));
    out.push_str(&format!("# Data qubits: 0..{}\n", num_data - 1));
    out.push_str(&format!(
        "# Z-ancillas: {}..{} ({} checks)\n",
        num_data,
        num_data + num_z - 1,
        num_z
    ));
    out.push_str(&format!(
        "# X-ancillas: {}..{} ({} checks)\n",
        num_data + num_z,
        total - 1,
        num_x
    ));

    let all_qubits: Vec<String> = (0..total).map(|q| q.to_string()).collect();
    out.push_str(&format!("R {}\n", all_qubits.join(" ")));
    if cfg.noise_p > 0.0 && cfg.noise_model == NoiseModel::CircuitLevel {
        out.push_str(&format!("X_ERROR({}) {}\n", cfg.noise_p, all_qubits.join(" ")));
    }
    out.push_str("TICK\n");

    let data_list: Vec<String> = (0..num_data).map(|q| q.to_string()).collect();
    let z_ancs: Vec<usize> = (0..num_z).map(|i| num_data + i).collect();
    let x_ancs: Vec<usize> = (0..num_x).map(|i| num_data + num_z + i).collect();
    let all_anc_list: Vec<String> = (num_data..total).map(|q| q.to_string()).collect();
    let x_anc_list: Vec<String> = x_ancs.iter().map(|q| q.to_string()).collect();
    let circuit_noise = cfg.noise_p > 0.0 && cfg.noise_model == NoiseModel::CircuitLevel;

    for round in 0..cfg.rounds {
        if cfg.noise_p > 0.0 {
            out.push_str(&format!(
                "DEPOLARIZE1({}) {}\n",
                cfg.noise_p,
                data_list.join(" ")
            ));
        }

        // Prepare X-ancillas in |+>.
        out.push_str(&format!("H {}\n", x_anc_list.join(" ")));
        if circuit_noise {
            out.push_str(&format!(
                "DEPOLARIZE1({}) {}\n",
                cfg.noise_p,
                x_anc_list.join(" ")
            ));
        }
        out.push_str("TICK\n");

        // Entangle stabilizers using either sequential or 4-layer N/Z-scheduled order.
        match cfg.cnot_order {
            CnotOrder::Sequential => {
                // Entangle Z-stabilizers: CX(data, z_anc).
                for (i, check) in layout.z_checks.iter().enumerate() {
                    let anc = z_ancs[i];
                    for &dq in &check.support {
                        out.push_str(&format!("CX {dq} {anc}\n"));
                        if circuit_noise {
                            out.push_str(&format!("DEPOLARIZE2({}) {dq} {anc}\n", cfg.noise_p));
                        }
                    }
                }
                // Entangle X-stabilizers: CX(x_anc, data).
                for (i, check) in layout.x_checks.iter().enumerate() {
                    let anc = x_ancs[i];
                    for &dq in &check.support {
                        out.push_str(&format!("CX {anc} {dq}\n"));
                        if circuit_noise {
                            out.push_str(&format!("DEPOLARIZE2({}) {anc} {dq}\n", cfg.noise_p));
                        }
                    }
                }
                out.push_str("TICK\n");
            }
            CnotOrder::Scheduled => {
                let d = layout.distance;
                // Perpendicular N/Z corner offsets (dr, dc) relative to (sr - 1, sc - 1):
                //   Z-checks (N-order): NW(0,0), SW(1,0), NE(0,1), SE(1,1)
                //   X-checks (Z-order): NW(0,0), NE(0,1), SW(1,0), SE(1,1)
                let z_order = [(0usize, 0usize), (1, 0), (0, 1), (1, 1)];
                let x_order = [(0usize, 0usize), (0, 1), (1, 0), (1, 1)];
                for layer in 0..4 {
                    let (zdr, zdc) = z_order[layer];
                    for (i, check) in layout.z_checks.iter().enumerate() {
                        if check.sr + zdr >= 1
                            && check.sr + zdr <= d
                            && check.sc + zdc >= 1
                            && check.sc + zdc <= d
                        {
                            let dq = (check.sr + zdr - 1) * d + (check.sc + zdc - 1);
                            let anc = z_ancs[i];
                            out.push_str(&format!("CX {dq} {anc}\n"));
                            if circuit_noise {
                                out.push_str(&format!("DEPOLARIZE2({}) {dq} {anc}\n", cfg.noise_p));
                            }
                        }
                    }
                    let (xdr, xdc) = x_order[layer];
                    for (i, check) in layout.x_checks.iter().enumerate() {
                        if check.sr + xdr >= 1
                            && check.sr + xdr <= d
                            && check.sc + xdc >= 1
                            && check.sc + xdc <= d
                        {
                            let dq = (check.sr + xdr - 1) * d + (check.sc + xdc - 1);
                            let anc = x_ancs[i];
                            out.push_str(&format!("CX {anc} {dq}\n"));
                            if circuit_noise {
                                out.push_str(&format!("DEPOLARIZE2({}) {anc} {dq}\n", cfg.noise_p));
                            }
                        }
                    }
                    out.push_str("TICK\n");
                }
            }
        }

        // Rotate X-ancillas back to Z-basis.
        out.push_str(&format!("H {}\n", x_anc_list.join(" ")));
        if circuit_noise {
            out.push_str(&format!(
                "DEPOLARIZE1({}) {}\n",
                cfg.noise_p,
                x_anc_list.join(" ")
            ));
        }
        out.push_str("TICK\n");

        // Measure and reset all ancillas (Z checks first, then X checks).
        if circuit_noise {
            out.push_str(&format!(
                "X_ERROR({}) {}\n",
                cfg.noise_p,
                all_anc_list.join(" ")
            ));
        }
        out.push_str(&format!("MR {}\n", all_anc_list.join(" ")));
        if circuit_noise {
            out.push_str(&format!(
                "X_ERROR({}) {}\n",
                cfg.noise_p,
                all_anc_list.join(" ")
            ));
        }

        if round == 0 {
            // In memory-Z starting from |0...0>, only Z-checks are deterministic in round 0.
            for i in 0..num_z {
                let offset = -(num_anc as isize - i as isize);
                out.push_str(&format!("DETECTOR rec[{offset}]\n"));
            }
        } else {
            for i in 0..num_anc {
                let cur = -(num_anc as isize - i as isize);
                let prev = cur - num_anc as isize;
                out.push_str(&format!("DETECTOR rec[{cur}] rec[{prev}]\n"));
            }
        }
        out.push_str("TICK\n");
    }

    // Final Z-basis data measurement.
    if circuit_noise {
        out.push_str(&format!("X_ERROR({}) {}\n", cfg.noise_p, data_list.join(" ")));
    }
    out.push_str(&format!("M {}\n", data_list.join(" ")));

    // Compare each final Z-check data parity with the last round's Z-ancilla measurement.
    for (i, check) in layout.z_checks.iter().enumerate() {
        let mut refs = Vec::with_capacity(check.support.len() + 1);
        for &dq in &check.support {
            let d_off = -(num_data as isize - dq as isize);
            refs.push(format!("rec[{d_off}]"));
        }
        let last_z_off = -(num_data as isize + num_anc as isize - i as isize);
        refs.push(format!("rec[{last_z_off}]"));
        out.push_str(&format!("DETECTOR {}\n", refs.join(" ")));
    }

    // Logical Z observable along the top row.
    let obs_refs: Vec<String> = layout
        .logical_z
        .iter()
        .map(|&dq| format!("rec[{}]", -(num_data as isize - dq as isize)))
        .collect();
    out.push_str(&format!("OBSERVABLE_INCLUDE(0) {}\n", obs_refs.join(" ")));

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn overlap_len(a: &[usize], b: &[usize]) -> usize {
        let sa: BTreeSet<usize> = a.iter().copied().collect();
        b.iter().filter(|x| sa.contains(x)).count()
    }

    #[test]
    fn all_stabilizers_and_logicals_commute_for_d3_d5_d7() {
        for d in [3usize, 5, 7] {
            let layout = SurfaceCodeLayout::new(d).unwrap();
            assert_eq!(layout.num_data, d * d);
            assert_eq!(layout.z_checks.len(), (d * d - 1) / 2);
            assert_eq!(layout.x_checks.len(), (d * d - 1) / 2);

            for z in &layout.z_checks {
                for x in &layout.x_checks {
                    assert_eq!(
                        overlap_len(&z.support, &x.support) % 2,
                        0,
                        "d={d}: Z check {:?} and X check {:?} anticommute",
                        z.support,
                        x.support
                    );
                }
            }

            for x in &layout.x_checks {
                assert_eq!(overlap_len(&layout.logical_z, &x.support) % 2, 0);
            }
            for z in &layout.z_checks {
                assert_eq!(overlap_len(&layout.logical_x, &z.support) % 2, 0);
            }
            assert_eq!(overlap_len(&layout.logical_z, &layout.logical_x) % 2, 1);
        }
    }

    #[test]
    fn generates_expected_detector_count_for_d3_r2() {
        let stim = generate_stim_circuit(SurfaceCodeConfig {
            distance: 3,
            rounds: 2,
            noise_p: 0.005,
            noise_model: NoiseModel::DataOnly,
            cnot_order: CnotOrder::Sequential,
        })
        .unwrap();
        let dets = stim.lines().filter(|l| l.starts_with("DETECTOR ")).count();
        // Round 0: 4 Z-detectors; Round 1: 8 detectors; Final readout: 4 Z-detectors = 16.
        assert_eq!(dets, 16);
        assert!(stim.contains("OBSERVABLE_INCLUDE(0) "));
        assert!(stim.contains("DEPOLARIZE1(0.005) "));
        assert!(!stim.contains("DEPOLARIZE2("));
    }

    #[test]
    fn circuit_level_noise_emits_two_qubit_and_readout_errors() {
        let stim = generate_stim_circuit(SurfaceCodeConfig {
            distance: 3,
            rounds: 2,
            noise_p: 0.005,
            noise_model: NoiseModel::CircuitLevel,
            cnot_order: CnotOrder::Sequential,
        })
        .unwrap();
        assert!(stim.contains("DEPOLARIZE2(0.005) "));
        assert!(stim.contains("DEPOLARIZE1(0.005) "));
        assert!(stim.contains("X_ERROR(0.005) "));
        assert!(stim.contains("noise_model=circuit"));
    }

    #[test]
    fn scheduled_cnot_order_emits_same_cnot_count_in_4_layers() {
        let seq = generate_stim_circuit(SurfaceCodeConfig {
            distance: 3,
            rounds: 2,
            noise_p: 0.0,
            noise_model: NoiseModel::DataOnly,
            cnot_order: CnotOrder::Sequential,
        })
        .unwrap();
        let sch = generate_stim_circuit(SurfaceCodeConfig {
            distance: 3,
            rounds: 2,
            noise_p: 0.0,
            noise_model: NoiseModel::DataOnly,
            cnot_order: CnotOrder::Scheduled,
        })
        .unwrap();
        let cx_seq = seq.lines().filter(|l| l.starts_with("CX ")).count();
        let cx_sch = sch.lines().filter(|l| l.starts_with("CX ")).count();
        let tick_seq = seq.lines().filter(|l| *l == "TICK").count();
        let tick_sch = sch.lines().filter(|l| *l == "TICK").count();
        assert_eq!(cx_seq, cx_sch);
        // 3 extra TICKs per round * 2 rounds = 6 extra TICKs.
        assert_eq!(tick_sch, tick_seq + 6);
        assert!(sch.contains("cnot_order=scheduled"));
    }
}
