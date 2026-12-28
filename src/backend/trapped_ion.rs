//! Abstract trapped-ion hardware model, mapper, and scheduler.
//!
//! # Important Honesty Notice
//! This module defines a **vendor-neutral, abstract instruction
//! representation** for studying trapped-ion compilation constraints
//! (zoned connectivity, ion shuttling/transport, motional heating, sympathetic
//! cooling, gate durations, and estimated fidelity). It does **not** represent
//! Qubitcore's or any vendor's proprietary hardware instruction set or actual
//! calibration data. All timing and error-rate defaults are illustrative
//! parameters for compiler modeling only.

use crate::backend::Backend;
use crate::ir::{IrGateKind, Operation, QuantumIr};
use std::fmt;

/// Abstract trapped-ion device model with zoned linear connectivity.
#[derive(Debug, Clone, PartialEq)]
pub struct TrappedIonDevice {
    pub name: String,
    pub num_physical_qubits: usize,
    pub num_qpus: usize,
    pub num_zones: usize,
    /// QPU module index owning each zone (`0..num_zones`).
    pub qpu_of_zone: Vec<usize>,
    /// Initial zone assignment for each physical qubit index (`0..num_physical_qubits`).
    pub initial_zone: Vec<usize>,
    pub single_qubit_duration_us: f64,
    pub two_qubit_duration_us: f64,
    pub measure_duration_us: f64,
    pub reset_duration_us: f64,
    pub shuttle_duration_per_hop_us: f64,
    pub cooling_duration_us: f64,
    /// Abstract photonic Bell-pair interconnect latency between distinct QPUs.
    pub photonic_link_duration_us: f64,
    pub single_qubit_error_rate: f64,
    pub two_qubit_error_rate: f64,
    pub measure_error_rate: f64,
    /// Abstract error rate of a cross-QPU photonic-link entangling gate.
    pub photonic_link_error_rate: f64,
    /// Abstract motional heating quanta added per zone hop.
    pub shuttle_heating_per_hop: f64,
    /// Heating threshold triggering an abstract `COOL` before the next 2Q gate.
    pub cooling_threshold: f64,
}

impl TrappedIonDevice {
    /// Construct an illustrative abstract single-QPU linear QCCD device.
    pub fn abstract_linear_qccd(num_physical_qubits: usize, qubits_per_zone: usize) -> Self {
        let qpz = qubits_per_zone.max(1);
        let num_zones = num_physical_qubits.max(1).div_ceil(qpz);
        let initial_zone = (0..num_physical_qubits).map(|q| q / qpz).collect();

        Self {
            name: "abstract-linear-qccd-v0".to_string(),
            num_physical_qubits,
            num_qpus: 1,
            num_zones,
            qpu_of_zone: vec![0; num_zones],
            initial_zone,
            // Illustrative abstract timing & error parameters (not vendor specs).
            single_qubit_duration_us: 10.0,
            two_qubit_duration_us: 200.0,
            measure_duration_us: 300.0,
            reset_duration_us: 50.0,
            shuttle_duration_per_hop_us: 150.0,
            cooling_duration_us: 120.0,
            photonic_link_duration_us: 1000.0,
            single_qubit_error_rate: 1e-4,
            two_qubit_error_rate: 3e-3,
            measure_error_rate: 5e-3,
            photonic_link_error_rate: 2e-2,
            shuttle_heating_per_hop: 0.6,
            cooling_threshold: 0.5,
        }
    }

    /// Construct an illustrative abstract **distributed multi-QPU** trapped-ion
    /// architecture linked by photonic interconnects.
    ///
    /// Intra-QPU gates across zones use ion `SHUTTLE` + `COOL`; inter-QPU gates
    /// use an abstract `PHOTONIC_LINK` entangling operation rather than
    /// shuttling ions across separate vacuum chambers.
    pub fn abstract_distributed_qccd(
        num_physical_qubits: usize,
        qubits_per_zone: usize,
        zones_per_qpu: usize,
    ) -> Self {
        let qpz = qubits_per_zone.max(1);
        let zpq = zones_per_qpu.max(1);
        let num_zones = num_physical_qubits.max(1).div_ceil(qpz);
        let num_qpus = num_zones.div_ceil(zpq);
        let qpu_of_zone = (0..num_zones).map(|z| z / zpq).collect();
        let initial_zone = (0..num_physical_qubits).map(|q| q / qpz).collect();

        Self {
            name: "abstract-distributed-qccd-v0".to_string(),
            num_physical_qubits,
            num_qpus,
            num_zones,
            qpu_of_zone,
            initial_zone,
            single_qubit_duration_us: 10.0,
            two_qubit_duration_us: 200.0,
            measure_duration_us: 300.0,
            reset_duration_us: 50.0,
            shuttle_duration_per_hop_us: 150.0,
            cooling_duration_us: 120.0,
            photonic_link_duration_us: 1000.0,
            single_qubit_error_rate: 1e-4,
            two_qubit_error_rate: 3e-3,
            measure_error_rate: 5e-3,
            photonic_link_error_rate: 2e-2,
            shuttle_heating_per_hop: 0.6,
            cooling_threshold: 0.5,
        }
    }
}

/// Abstract, vendor-neutral trapped-ion instruction representation.
#[derive(Debug, Clone, PartialEq)]
pub enum AbstractIonInst {
    SingleQubit {
        op: &'static str,
        phys: usize,
        params: Vec<f64>,
        start_us: f64,
        duration_us: f64,
    },
    TwoQubit {
        op: &'static str,
        control: usize,
        target: usize,
        zone: usize,
        start_us: f64,
        duration_us: f64,
    },
    Shuttle {
        phys: usize,
        from_zone: usize,
        to_zone: usize,
        start_us: f64,
        duration_us: f64,
    },
    Cool {
        zone: usize,
        start_us: f64,
        duration_us: f64,
    },
    PhotonicEntangle {
        op: &'static str,
        control: usize,
        target: usize,
        src_qpu: usize,
        dst_qpu: usize,
        start_us: f64,
        duration_us: f64,
    },
    Measure {
        phys: usize,
        clbit: usize,
        start_us: f64,
        duration_us: f64,
    },
    Reset {
        phys: usize,
        start_us: f64,
        duration_us: f64,
    },
    Barrier {
        phys_qubits: Vec<usize>,
    },
}

impl fmt::Display for AbstractIonInst {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SingleQubit {
                op,
                phys,
                params,
                start_us,
                duration_us,
            } => {
                if params.is_empty() {
                    write!(
                        f,
                        "[{start_us:7.1} us +{duration_us:5.1}] {op} p[{phys}]"
                    )
                } else {
                    let ps: Vec<String> = params.iter().map(|v| format!("{v:.6}")).collect();
                    write!(
                        f,
                        "[{start_us:7.1} us +{duration_us:5.1}] {op}({}) p[{phys}]",
                        ps.join(", ")
                    )
                }
            }
            Self::TwoQubit {
                op,
                control,
                target,
                zone,
                start_us,
                duration_us,
            } => write!(
                f,
                "[{start_us:7.1} us +{duration_us:5.1}] {op} p[{control}], p[{target}] @zone{zone}"
            ),
            Self::Shuttle {
                phys,
                from_zone,
                to_zone,
                start_us,
                duration_us,
            } => write!(
                f,
                "[{start_us:7.1} us +{duration_us:5.1}] SHUTTLE p[{phys}] zone{from_zone} -> zone{to_zone}"
            ),
            Self::Cool {
                zone,
                start_us,
                duration_us,
            } => write!(f, "[{start_us:7.1} us +{duration_us:5.1}] COOL zone{zone}"),
            Self::PhotonicEntangle {
                op,
                control,
                target,
                src_qpu,
                dst_qpu,
                start_us,
                duration_us,
            } => write!(
                f,
                "[{start_us:7.1} us +{duration_us:5.1}] PHOTONIC_LINK_{op} p[{control}]@qpu{src_qpu}, p[{target}]@qpu{dst_qpu}"
            ),
            Self::Measure {
                phys,
                clbit,
                start_us,
                duration_us,
            } => write!(
                f,
                "[{start_us:7.1} us +{duration_us:5.1}] MEASURE p[{phys}] -> c[{clbit}]"
            ),
            Self::Reset {
                phys,
                start_us,
                duration_us,
            } => write!(f, "[{start_us:7.1} us +{duration_us:5.1}] RESET p[{phys}]"),
            Self::Barrier { phys_qubits } => {
                let qs: Vec<String> = phys_qubits.iter().map(|p| format!("p[{p}]")).collect();
                write!(f, "[   sync           ] BARRIER {}", qs.join(", "))
            }
        }
    }
}

/// Output schedule produced by mapping and scheduling a [`QuantumIr`].
#[derive(Debug, Clone, PartialEq)]
pub struct TrappedIonSchedule {
    pub device_name: String,
    pub logical_to_physical: Vec<usize>,
    pub instructions: Vec<AbstractIonInst>,
    pub total_duration_us: f64,
    pub estimated_fidelity: f64,
    pub shuttle_count: usize,
    pub cooling_count: usize,
    pub photonic_link_count: usize,
    pub two_qubit_gate_count: usize,
}

impl TrappedIonSchedule {
    pub fn format_text(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "# Abstract Trapped-Ion Schedule (model: {})\n",
            self.device_name
        ));
        out.push_str(
            "# NOTE: Vendor-neutral abstract IR — NOT a proprietary hardware instruction set.\n",
        );
        let map_str: Vec<String> = self
            .logical_to_physical
            .iter()
            .enumerate()
            .map(|(l, p)| format!("q[{l}]->p[{p}]"))
            .collect();
        out.push_str(&format!("# Initial mapping: {}\n", map_str.join(", ")));
        for inst in &self.instructions {
            out.push_str(&format!("{inst}\n"));
        }
        out.push_str(&format!(
            "# Summary: duration={:.1} us | est_fidelity={:.6} | shuttles={} | cools={} | photonic_links={} | 2q_gates={}\n",
            self.total_duration_us,
            self.estimated_fidelity,
            self.shuttle_count,
            self.cooling_count,
            self.photonic_link_count,
            self.two_qubit_gate_count
        ));
        out
    }
}

/// Map and schedule a [`QuantumIr`] onto an abstract [`TrappedIonDevice`].
pub fn compile_to_trapped_ion(
    ir: &QuantumIr,
    device: &TrappedIonDevice,
) -> Result<TrappedIonSchedule, String> {
    if ir.num_qubits > device.num_physical_qubits {
        return Err(format!(
            "circuit requires {} qubits, but abstract device '{}' has only {}",
            ir.num_qubits, device.name, device.num_physical_qubits
        ));
    }

    // Deterministic identity initial allocation: q[i] -> p[i].
    let l2p: Vec<usize> = (0..ir.num_qubits).collect();
    let mut current_zone = device.initial_zone.clone();
    let mut qubit_ready = vec![0.0f64; device.num_physical_qubits];
    let mut zone_ready = vec![0.0f64; device.num_zones];
    let mut zone_heating = vec![0.0f64; device.num_zones];

    let mut instructions = Vec::new();
    let mut estimated_fidelity = 1.0f64;
    let mut shuttle_count = 0usize;
    let mut cooling_count = 0usize;
    let mut photonic_link_count = 0usize;
    let mut two_qubit_gate_count = 0usize;

    for op in &ir.ops {
        if op.condition().is_some() {
            return Err(
                "abstract trapped-ion scheduler does not yet model classical IF feed-forward"
                    .to_string(),
            );
        }

        match op {
            Operation::Gate(g) if !g.kind.is_two_qubit() => {
                let phys = l2p[g.qubits[0].index()];
                let zone = current_zone[phys];
                let start = qubit_ready[phys].max(zone_ready[zone]);
                let end = start + device.single_qubit_duration_us;
                qubit_ready[phys] = end;
                instructions.push(AbstractIonInst::SingleQubit {
                    op: g.kind.name(),
                    phys,
                    params: g.params.clone(),
                    start_us: start,
                    duration_us: device.single_qubit_duration_us,
                });
                estimated_fidelity *= 1.0 - device.single_qubit_error_rate;
            }
            Operation::Gate(g) => {
                let pc = l2p[g.qubits[0].index()];
                let pt = l2p[g.qubits[1].index()];
                let zc = current_zone[pc];
                let zt = current_zone[pt];
                let qc = device.qpu_of_zone[zc];
                let qt = device.qpu_of_zone[zt];

                let op_name = match g.kind {
                    IrGateKind::Cnot => "ENTANGLE_CNOT",
                    IrGateKind::Cz => "ENTANGLE_CZ",
                    IrGateKind::Swap => "ENTANGLE_SWAP",
                    other => other.name(),
                };

                if qc != qt {
                    // Cross-QPU interaction: use an abstract photonic Bell-pair interconnect
                    // rather than physically shuttling ions between vacuum chambers.
                    let start = qubit_ready[pc]
                        .max(qubit_ready[pt])
                        .max(zone_ready[zc])
                        .max(zone_ready[zt]);
                    let end = start + device.photonic_link_duration_us;
                    qubit_ready[pc] = end;
                    qubit_ready[pt] = end;
                    zone_ready[zc] = end;
                    zone_ready[zt] = end;
                    photonic_link_count += 1;
                    two_qubit_gate_count += 1;

                    instructions.push(AbstractIonInst::PhotonicEntangle {
                        op: op_name,
                        control: pc,
                        target: pt,
                        src_qpu: qc,
                        dst_qpu: qt,
                        start_us: start,
                        duration_us: device.photonic_link_duration_us,
                    });
                    estimated_fidelity *= 1.0 - device.photonic_link_error_rate;
                } else {
                    if zc != zt {
                        // Intra-QPU, cross-zone: shuttle target qubit into control qubit's zone.
                        let hops = zc.abs_diff(zt);
                        let dur = device.shuttle_duration_per_hop_us * (hops as f64);
                        let start = qubit_ready[pt].max(zone_ready[zt]).max(zone_ready[zc]);
                        let end = start + dur;
                        qubit_ready[pt] = end;
                        zone_ready[zc] = end;
                        zone_ready[zt] = end;
                        current_zone[pt] = zc;
                        zone_heating[zc] += device.shuttle_heating_per_hop * (hops as f64);
                        shuttle_count += 1;
                        instructions.push(AbstractIonInst::Shuttle {
                            phys: pt,
                            from_zone: zt,
                            to_zone: zc,
                            start_us: start,
                            duration_us: dur,
                        });
                    }

                    // Insert sympathetic cooling if accumulated motional heating exceeds threshold.
                    if zone_heating[zc] > device.cooling_threshold {
                        let start = zone_ready[zc].max(qubit_ready[pc]).max(qubit_ready[pt]);
                        let end = start + device.cooling_duration_us;
                        zone_ready[zc] = end;
                        qubit_ready[pc] = end;
                        qubit_ready[pt] = end;
                        zone_heating[zc] = 0.0;
                        cooling_count += 1;
                        instructions.push(AbstractIonInst::Cool {
                            zone: zc,
                            start_us: start,
                            duration_us: device.cooling_duration_us,
                        });
                    }

                    let start = qubit_ready[pc].max(qubit_ready[pt]).max(zone_ready[zc]);
                    let end = start + device.two_qubit_duration_us;
                    qubit_ready[pc] = end;
                    qubit_ready[pt] = end;
                    zone_ready[zc] = end;
                    two_qubit_gate_count += 1;

                    instructions.push(AbstractIonInst::TwoQubit {
                        op: op_name,
                        control: pc,
                        target: pt,
                        zone: zc,
                        start_us: start,
                        duration_us: device.two_qubit_duration_us,
                    });
                    estimated_fidelity *= 1.0 - device.two_qubit_error_rate;
                }
            }
            Operation::Measure { qubit, target, .. } => {
                let phys = l2p[qubit.index()];
                let zone = current_zone[phys];
                let start = qubit_ready[phys].max(zone_ready[zone]);
                let end = start + device.measure_duration_us;
                qubit_ready[phys] = end;
                instructions.push(AbstractIonInst::Measure {
                    phys,
                    clbit: target.index(),
                    start_us: start,
                    duration_us: device.measure_duration_us,
                });
                estimated_fidelity *= 1.0 - device.measure_error_rate;
            }
            Operation::Reset { qubit, .. } => {
                let phys = l2p[qubit.index()];
                let zone = current_zone[phys];
                let start = qubit_ready[phys].max(zone_ready[zone]);
                let end = start + device.reset_duration_us;
                qubit_ready[phys] = end;
                instructions.push(AbstractIonInst::Reset {
                    phys,
                    start_us: start,
                    duration_us: device.reset_duration_us,
                });
            }
            Operation::Barrier { qubits, .. } => {
                let phys_qubits: Vec<usize> = qubits.iter().map(|q| l2p[q.index()]).collect();
                let sync_time = phys_qubits
                    .iter()
                    .map(|&p| qubit_ready[p])
                    .fold(0.0f64, f64::max);
                for &p in &phys_qubits {
                    qubit_ready[p] = sync_time;
                }
                instructions.push(AbstractIonInst::Barrier { phys_qubits });
            }
        }
    }

    let total_duration_us = qubit_ready
        .into_iter()
        .chain(zone_ready)
        .fold(0.0f64, f64::max);

    Ok(TrappedIonSchedule {
        device_name: device.name.clone(),
        logical_to_physical: l2p,
        instructions,
        total_duration_us,
        estimated_fidelity,
        shuttle_count,
        cooling_count,
        photonic_link_count,
        two_qubit_gate_count,
    })
}

/// Backend emitting an abstract single-QPU linear QCCD trapped-ion schedule.
#[derive(Debug, Default)]
pub struct TrappedIonBackend;

impl Backend for TrappedIonBackend {
    fn name(&self) -> &'static str {
        "trapped-ion"
    }

    fn emit(&self, ir: &QuantumIr) -> Result<String, String> {
        let device = TrappedIonDevice::abstract_linear_qccd(ir.num_qubits.max(2), 2);
        let schedule = compile_to_trapped_ion(ir, &device)?;
        Ok(schedule.format_text())
    }
}

/// Backend emitting an abstract **distributed multi-QPU** trapped-ion schedule
/// (2 qubits/zone, 1 zone/QPU default for clear cross-QPU link modeling).
#[derive(Debug, Default)]
pub struct DistributedTrappedIonBackend;

impl Backend for DistributedTrappedIonBackend {
    fn name(&self) -> &'static str {
        "distributed-ion"
    }

    fn emit(&self, ir: &QuantumIr) -> Result<String, String> {
        let device = TrappedIonDevice::abstract_distributed_qccd(ir.num_qubits.max(4), 2, 1);
        let schedule = compile_to_trapped_ion(ir, &device)?;
        Ok(schedule.format_text())
    }
}

/// Convenience helper emitting an abstract trapped-ion schedule with default
/// 2-qubits-per-zone linear QCCD parameters.
pub fn emit(ir: &QuantumIr) -> Result<String, String> {
    TrappedIonBackend.emit(ir)
}

/// Convenience helper emitting an abstract distributed multi-QPU schedule.
pub fn emit_distributed(ir: &QuantumIr) -> Result<String, String> {
    DistributedTrappedIonBackend.emit(ir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer, parser, semantic};

    fn parse_ir(src: &str) -> QuantumIr {
        let tokens = lexer::lex(src).unwrap();
        let ast = parser::parse(&tokens).unwrap();
        semantic::analyze(&ast).unwrap().ir
    }

    #[test]
    fn single_zone_circuit_requires_no_shuttle_or_cool() {
        let ir = parse_ir("qubits 2\nH 0\nCNOT 0 1\nMEASURE 0\nMEASURE 1\n");
        let dev = TrappedIonDevice::abstract_linear_qccd(2, 2);
        let sched = compile_to_trapped_ion(&ir, &dev).unwrap();
        assert_eq!(sched.shuttle_count, 0);
        assert_eq!(sched.cooling_count, 0);
        assert_eq!(sched.two_qubit_gate_count, 1);
        assert!(sched.estimated_fidelity > 0.9 && sched.estimated_fidelity < 1.0);
    }

    #[test]
    fn cross_zone_cnot_inserts_shuttle_and_cooling() {
        let ir = parse_ir("qubits 4\nH 0\nCNOT 0 3\nMEASURE 0\nMEASURE 3\n");
        let dev = TrappedIonDevice::abstract_linear_qccd(4, 2);
        let sched = compile_to_trapped_ion(&ir, &dev).unwrap();
        assert_eq!(sched.shuttle_count, 1);
        assert_eq!(sched.cooling_count, 1);
        assert_eq!(sched.two_qubit_gate_count, 1);
        let text = sched.format_text();
        assert!(text.contains("SHUTTLE p[3] zone1 -> zone0"));
        assert!(text.contains("COOL zone0"));
    }

    #[test]
    fn rejects_circuit_larger_than_device() {
        let ir = parse_ir("qubits 4\nH 0\n");
        let dev = TrappedIonDevice::abstract_linear_qccd(2, 2);
        assert!(compile_to_trapped_ion(&ir, &dev).is_err());
    }

    #[test]
    fn cross_qpu_gate_uses_photonic_link_instead_of_shuttle() {
        let ir = parse_ir("qubits 4\nH 0\nCNOT 0 1\nCNOT 1 2\nMEASURE 0\nMEASURE 2\n");
        let dev = TrappedIonDevice::abstract_distributed_qccd(4, 2, 1);
        let sched = compile_to_trapped_ion(&ir, &dev).unwrap();
        assert_eq!(sched.photonic_link_count, 1);
        assert_eq!(sched.shuttle_count, 0);
        assert_eq!(sched.cooling_count, 0);
        assert!(sched
            .format_text()
            .contains("PHOTONIC_LINK_ENTANGLE_CNOT p[1]@qpu0, p[2]@qpu1"));
    }

    #[test]
    fn distributed_device_supports_both_intra_qpu_shuttle_and_photonic_links() {
        let ir = parse_ir("qubits 8\nCNOT 0 3\nCNOT 3 4\n");
        // 2 qubits/zone, 2 zones/QPU -> zones {0,1} in qpu0, zones {2,3} in qpu1.
        let dev = TrappedIonDevice::abstract_distributed_qccd(8, 2, 2);
        let sched = compile_to_trapped_ion(&ir, &dev).unwrap();
        assert_eq!(sched.shuttle_count, 1);
        assert_eq!(sched.cooling_count, 1);
        assert_eq!(sched.photonic_link_count, 1);
    }
}
