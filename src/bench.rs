//! Reproducible compiler benchmark suite.
//!
//! Measures compilation latency, gate count, two-qubit gate count, and ASAP
//! circuit depth before and after default optimization passes across a fixed
//! set of circuits.

use crate::backend::TargetBackend;
use crate::{compile_with_options, CompileOptions};
use std::time::Instant;

struct BenchCase {
    name: &'static str,
    source: &'static str,
}

/// Run the deterministic benchmark suite and return a Markdown summary table.
pub fn run_benchmarks(iterations: usize) -> String {
    let iters = iterations.max(1);
    let cases = [
        BenchCase {
            name: "bell",
            source: "qubits 2\nH 0\nCNOT 0 1\nMEASURE 0\nMEASURE 1\n",
        },
        BenchCase {
            name: "opt_demo",
            source: "qubits 2\nRX(0.5) 0\nRX(0.5) 0\nH 1\nH 1\nRZ(0.0) 1\nCNOT 0 1\nMEASURE 0\nMEASURE 1\n",
        },
        BenchCase {
            name: "ghz4",
            source: "qubits 4\nH 0\nCNOT 0 1\nCNOT 1 2\nCNOT 2 3\nMEASURE 0\nMEASURE 1\nMEASURE 2\nMEASURE 3\n",
        },
        BenchCase {
            name: "repeat_demo",
            source: "qubits 2\nREPEAT 2 {\n  CZ 0 1\n  H 0\n}\nSWAP 0 1\nMEASURE 0\nMEASURE 1\n",
        },
        BenchCase {
            name: "redundant_4q",
            source: "qubits 4\nREPEAT 4 {\n  H 0\n  H 0\n  RZ(0.25) 1\n  RZ(0.25) 1\n  CNOT 0 1\n  CNOT 0 1\n  X 2\n  X 2\n  T 3\n  TDG 3\n}\nMEASURE 0\nMEASURE 1\n",
        },
    ];

    let mut out = String::new();
    out.push_str(&format!(
        "QubitForge Compiler Benchmark ({iters} iterations per circuit, backend=openqasm2, --opt)\n\n"
    ));
    out.push_str("| Circuit | Qubits | Gates (before->after) | 2Q Gates | Depth (before->after) | Avg Latency (us) |\n");
    out.push_str("|---------|-------:|----------------------:|---------:|----------------------:|-----------------:|\n");

    let opts = CompileOptions {
        optimize: true,
        decompose: false,
        backend: TargetBackend::OpenQasm2,
    };

    for case in &cases {
        // Warm-up run
        let sample = compile_with_options(case.source, opts)
            .expect("built-in benchmark circuit must compile");

        let start = Instant::now();
        for _ in 0..iters {
            let _ = compile_with_options(case.source, opts);
        }
        let elapsed_us = start.elapsed().as_secs_f64() * 1_000_000.0;
        let avg_us = elapsed_us / (iters as f64);

        out.push_str(&format!(
            "| {:<7} | {:>6} | {:>9} -> {:<8} | {:>3} -> {:<2} | {:>9} -> {:<8} | {:>16.2} |\n",
            case.name,
            sample.stats_after.qubits,
            sample.stats_before.gate_count,
            sample.stats_after.gate_count,
            sample.stats_before.two_qubit_gates,
            sample.stats_after.two_qubit_gates,
            sample.stats_before.depth,
            sample.stats_after.depth,
            avg_us,
        ));
    }

    out
}
