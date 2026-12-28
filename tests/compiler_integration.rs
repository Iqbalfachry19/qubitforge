use qubitforge::backend::TargetBackend;
use qubitforge::ir::{Operation, QubitId};
use qubitforge::optimizer::{optimize, BasisDecomposePass, OptimizationPass};
use qubitforge::simulator::{simulate_unitary, states_equivalent_up_to_global_phase};
use qubitforge::{compile_pipeline, compile_with_options, lexer, parser, semantic, CompileOptions};

#[test]
fn compiles_bell_state_example_deterministically() {
    let source = include_str!("../examples/bell.qf");
    let r1 = compile_pipeline(source, false).unwrap();
    let r2 = compile_pipeline(source, true).unwrap();

    let expected = "\
OPENQASM 2.0;
include \"qelib1.inc\";
qreg q[2];
creg c[2];
h q[0];
cx q[0],q[1];
measure q[0] -> c[0];
measure q[1] -> c[1];
";
    assert_eq!(r1.qasm, expected);
    assert_eq!(r2.qasm, expected);
    assert_eq!(r1.stats_before.gate_count, 2);
    assert_eq!(r1.stats_before.two_qubit_gates, 1);
    assert_eq!(r1.stats_before.measurement_count, 2);
    assert_eq!(r1.stats_before.depth, 3);
    assert!(r1.warnings.is_empty());
}

#[test]
fn optimizer_preserves_statevector_equivalence_across_passes() {
    let circuits = [
        // Involutions + disjoint commuting cancellation
        "qubits 2\nH 0\nX 1\nH 0\nX 1\nCNOT 0 1\nCNOT 0 1\n",
        // Rotation fusion & identity elimination
        "qubits 2\nH 0\nRZ(0.3) 0\nRZ(-0.3) 0\nRX(0.5) 1\nRX(1.0) 1\nRY(0.0) 0\n",
        // Adjoint pairs S/SDG, T/TDG, CZ, SWAP
        "qubits 2\nH 0\nS 0\nSDG 0\nT 0\nTDG 0\nCZ 0 1\nCZ 0 1\nSWAP 0 1\nSWAP 0 1\n",
        // Barrier prevents cancellation
        "qubits 1\nH 0\nBARRIER 0\nH 0\n",
        // Full rotation by 2*pi (global phase -I)
        "qubits 1\nH 0\nRX(6.283185307179586) 0\n",
    ];

    for src in circuits {
        let tokens = lexer::lex(src).unwrap();
        let ast = parser::parse(&tokens).unwrap();
        let sem = semantic::analyze(&ast).unwrap();
        let (opt_ir, _reports) = optimize(&sem.ir);

        let psi_before = simulate_unitary(&sem.ir).unwrap();
        let psi_after = simulate_unitary(&opt_ir).unwrap();

        assert!(
            states_equivalent_up_to_global_phase(&psi_before, &psi_after, 1e-10),
            "optimization changed statevector for circuit:\n{src}"
        );
    }
}

#[test]
fn barrier_blocks_adjacent_cancellation() {
    let src = "qubits 1\nH 0\nBARRIER 0\nH 0\n";
    let res = compile_pipeline(src, true).unwrap();
    assert_eq!(res.stats_after.gate_count, 2);
}

#[test]
fn rotation_fusion_and_cancellation_in_opt_demo() {
    let source = include_str!("../examples/opt_demo.qf");
    let res = compile_pipeline(source, true).unwrap();
    assert_eq!(res.stats_before.gate_count, 6);
    assert_eq!(res.stats_after.gate_count, 2);
    assert!(res.qasm.contains("rx(1) q[0];"));
    assert!(res.qasm.contains("cx q[0],q[1];"));
    assert!(!res.qasm.contains("h q[1];"));
    assert!(!res.qasm.contains("rz("));
}

#[test]
fn reports_structured_diagnostics_with_spans() {
    let src = "qubits 2\nH 0\nCNOT 1 1\nX 5\n";
    let errs = compile_pipeline(src, false).unwrap_err();
    assert_eq!(errs.len(), 2);
    assert_eq!(errs[0].code, "E207");
    assert_eq!(errs[0].span.unwrap().line, 3);
    assert_eq!(errs[1].code, "E203");
    assert_eq!(errs[1].span.unwrap().line, 4);
}

#[test]
fn tracks_two_qubit_interactions_in_ir() {
    let src = "qubits 3\nCNOT 0 1\nCZ 2 1\nCNOT 1 0\n";
    let res = compile_pipeline(src, false).unwrap();
    let edges = res.ir.two_qubit_interactions();
    assert_eq!(edges.len(), 2);
    assert!(edges.contains(&(QubitId(0), QubitId(1))));
    assert!(edges.contains(&(QubitId(1), QubitId(2))));
    assert!(matches!(res.ir.ops[0], Operation::Gate(_)));
}

#[test]
fn emits_openqasm3_for_feedforward_example() {
    let source = include_str!("../examples/feedforward.qf");
    let res = compile_with_options(
        source,
        CompileOptions {
            optimize: false,
            decompose: false,
            backend: TargetBackend::OpenQasm3,
        },
    )
    .unwrap();

    let expected = "\
OPENQASM 3.0;
include \"stdgates.inc\";
qubit[2] q;
bit[2] c;
h q[0];
cx q[0], q[1];
c[0] = measure q[0];
if (c[0] == 1) x q[1];
c[1] = measure q[1];
";
    assert_eq!(res.qasm, expected);
    assert!(res.warnings.is_empty());
}

#[test]
fn openqasm2_rejects_classical_condition_explicitly() {
    let source = include_str!("../examples/feedforward.qf");
    let errs = compile_pipeline(source, false).unwrap_err();
    assert_eq!(errs[0].code, "E300");
}

#[test]
fn basis_decompose_preserves_statevector_equivalence() {
    let circuits = [
        "qubits 2\nH 0\nCZ 0 1\n",
        "qubits 2\nX 0\nSWAP 0 1\n",
        "qubits 2\nH 0\nS 0\nCZ 1 0\nSWAP 0 1\n",
    ];

    for src in circuits {
        let tokens = lexer::lex(src).unwrap();
        let ast = parser::parse(&tokens).unwrap();
        let sem = semantic::analyze(&ast).unwrap();
        let (decomposed, _report) = BasisDecomposePass.run(&sem.ir);

        let psi_before = simulate_unitary(&sem.ir).unwrap();
        let psi_after = simulate_unitary(&decomposed).unwrap();
        assert!(
            states_equivalent_up_to_global_phase(&psi_before, &psi_after, 1e-10),
            "decomposition changed statevector for circuit:\n{src}"
        );
    }
}

#[test]
fn unrolls_repeat_and_decomposes_repeat_demo() {
    let source = include_str!("../examples/repeat_demo.qf");
    let res = compile_with_options(
        source,
        CompileOptions {
            optimize: true,
            decompose: true,
            backend: TargetBackend::OpenQasm3,
        },
    )
    .unwrap();
    assert!(!res.qasm.contains("cz "));
    assert!(!res.qasm.contains("swap "));
    assert!(res.qasm.contains("cx "));
    assert!(res
        .ir
        .metadata
        .notes
        .iter()
        .any(|n| n.contains("unrolled REPEAT")));
}

#[test]
fn emits_stim_for_clifford_bell_state() {
    let source = include_str!("../examples/bell.qf");
    let res = compile_with_options(
        source,
        CompileOptions {
            optimize: false,
            decompose: false,
            backend: TargetBackend::Stim,
        },
    )
    .unwrap();
    assert!(res.qasm.contains("H 0\n"));
    assert!(res.qasm.contains("CX 0 1\n"));
    assert!(res.qasm.contains("M 0\n"));
    assert!(res.qasm.contains("M 1\n"));
}

#[test]
fn stim_backend_rejects_non_clifford_opt_demo() {
    let source = include_str!("../examples/opt_demo.qf");
    let errs = compile_with_options(
        source,
        CompileOptions {
            optimize: false,
            decompose: false,
            backend: TargetBackend::Stim,
        },
    )
    .unwrap_err();
    assert_eq!(errs[0].code, "E300");
    assert!(errs[0].message.contains("Clifford"));
}

#[test]
fn emits_abstract_trapped_ion_schedule_for_ghz4() {
    let source = include_str!("../examples/ghz4.qf");
    let res = compile_with_options(
        source,
        CompileOptions {
            optimize: false,
            decompose: false,
            backend: TargetBackend::TrappedIon,
        },
    )
    .unwrap();
    assert!(res.qasm.contains("Vendor-neutral abstract IR"));
    assert!(res.qasm.contains("SHUTTLE"));
    assert!(res.qasm.contains("COOL"));
    assert!(res.qasm.contains("ENTANGLE_CNOT"));
}
