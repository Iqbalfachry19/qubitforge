use qubitforge::backend::TargetBackend;
use qubitforge::bench;
use qubitforge::qec::decoder;
use qubitforge::qec::repetition::{generate_stim_circuit, RepetitionCodeConfig};
use qubitforge::qec::resource::{format_resource_estimate, ResourceQuery};
use qubitforge::qec::surface::{
    generate_stim_circuit as generate_surface_stim, CnotOrder, NoiseModel, SurfaceCodeConfig,
};
use qubitforge::{compile_with_options, qec, CompileOptions};
use std::{env, fs, process};

fn print_help() {
    println!(
        "\
QubitForge - extensible Rust-based quantum compiler

USAGE:
  qubitforge compile <input.qf> [--opt] [--decompose] [--backend openqasm2|openqasm3|stim|trapped-ion|distributed-ion] [--stats]
  qubitforge qec-stim [--distance <odd>=3] [--rounds <N>=3] [--noise <p>=0.01]
  qubitforge qec-surface-stim [--distance <odd>=3] [--rounds <N>=3] [--noise <p>=0.005] [--noise-model data|circuit] [--cnot-order sequential|scheduled]
  qubitforge qec-uf-bench [--shots <N>=10000] [--seed <S>=42]
  qubitforge qec-resources [--logical <K>=100] [--p <p>=0.001] [--target <eps>=1e-6] [--threshold <pth>=0.0065]
  qubitforge bench [--iterations <N>=100]
  qubitforge qec-demo
  qubitforge help

DSL instructions:
  qubits <N>
  H <q> | X <q> | Y <q> | Z <q> | S <q> | SDG <q> | T <q> | TDG <q>
  RX(<angle>) <q> | RY(<angle>) <q> | RZ(<angle>) <q>
  CNOT <c> <t> | CZ <a> <b> | SWAP <a> <b>
  MEASURE <q> | RESET <q> | BARRIER [q1 q2 ...]
  IF c[<bit>] == <0|1> <gate-or-measure>
  REPEAT <count> {{ <statements...> }}
"
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        print_help();
        return;
    }

    match args[1].as_str() {
        "compile" => {
            if args.len() < 3 {
                eprintln!("error: provide an input .qf file");
                process::exit(2);
            }
            let path = &args[2];
            let source = fs::read_to_string(path).unwrap_or_else(|e| {
                eprintln!("error reading {path}: {e}");
                process::exit(2);
            });

            let mut optimize = false;
            let mut decompose = false;
            let mut show_stats = false;
            let mut backend = TargetBackend::OpenQasm2;

            let mut i = 3;
            while i < args.len() {
                match args[i].as_str() {
                    "--opt" => optimize = true,
                    "--decompose" => decompose = true,
                    "--stats" => show_stats = true,
                    "--backend" => {
                        let Some(name) = args.get(i + 1) else {
                            eprintln!("error: --backend requires 'openqasm2' or 'openqasm3'");
                            process::exit(2);
                        };
                        backend = TargetBackend::parse(name).unwrap_or_else(|| {
                            eprintln!(
                                "error: unknown backend '{name}' (expected 'openqasm2', 'openqasm3', 'stim', 'trapped-ion', or 'distributed-ion')"
                            );
                            process::exit(2);
                        });
                        i += 1;
                    }
                    other => {
                        eprintln!("error: unknown option '{other}'");
                        process::exit(2);
                    }
                }
                i += 1;
            }

            let options = CompileOptions {
                optimize,
                decompose,
                backend,
            };

            match compile_with_options(&source, options) {
                Ok(result) => {
                    for warning in &result.warnings {
                        eprintln!("{}", warning.render(Some(&source)));
                    }
                    print!("{}", result.qasm);
                    if show_stats {
                        eprintln!(
                            "\nstats: qubits={} gates={}->{} (2q={}->{}) depth={}->{} meas={}",
                            result.stats_after.qubits,
                            result.stats_before.gate_count,
                            result.stats_after.gate_count,
                            result.stats_before.two_qubit_gates,
                            result.stats_after.two_qubit_gates,
                            result.stats_before.depth,
                            result.stats_after.depth,
                            result.stats_after.measurement_count,
                        );
                    }
                }
                Err(errors) => {
                    for error in errors {
                        eprintln!("{}", error.render(Some(&source)));
                    }
                    process::exit(1);
                }
            }
        }
        "qec-stim" => {
            let mut distance = 3usize;
            let mut rounds = 3usize;
            let mut noise_p = 0.01f64;

            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--distance" => {
                        let Some(val) = args.get(i + 1) else {
                            eprintln!("error: --distance requires an odd integer >= 3");
                            process::exit(2);
                        };
                        distance = val.parse().unwrap_or_else(|_| {
                            eprintln!("error: invalid --distance '{val}'");
                            process::exit(2);
                        });
                        i += 1;
                    }
                    "--rounds" => {
                        let Some(val) = args.get(i + 1) else {
                            eprintln!("error: --rounds requires a positive integer");
                            process::exit(2);
                        };
                        rounds = val.parse().unwrap_or_else(|_| {
                            eprintln!("error: invalid --rounds '{val}'");
                            process::exit(2);
                        });
                        i += 1;
                    }
                    "--noise" => {
                        let Some(val) = args.get(i + 1) else {
                            eprintln!("error: --noise requires a float in [0.0, 1.0)");
                            process::exit(2);
                        };
                        noise_p = val.parse().unwrap_or_else(|_| {
                            eprintln!("error: invalid --noise '{val}'");
                            process::exit(2);
                        });
                        i += 1;
                    }
                    other => {
                        eprintln!("error: unknown option '{other}'");
                        process::exit(2);
                    }
                }
                i += 1;
            }

            let cfg = RepetitionCodeConfig {
                distance,
                rounds,
                noise_p,
            };
            match generate_stim_circuit(cfg) {
                Ok(stim) => print!("{stim}"),
                Err(err) => {
                    eprintln!("error: {err}");
                    process::exit(1);
                }
            }
        }
        "qec-surface-stim" => {
            let mut distance = 3usize;
            let mut rounds = 3usize;
            let mut noise_p = 0.005f64;
            let mut noise_model = NoiseModel::DataOnly;
            let mut cnot_order = CnotOrder::Sequential;

            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--distance" => {
                        let Some(val) = args.get(i + 1) else {
                            eprintln!("error: --distance requires an odd integer >= 3");
                            process::exit(2);
                        };
                        distance = val.parse().unwrap_or_else(|_| {
                            eprintln!("error: invalid --distance '{val}'");
                            process::exit(2);
                        });
                        i += 1;
                    }
                    "--rounds" => {
                        let Some(val) = args.get(i + 1) else {
                            eprintln!("error: --rounds requires a positive integer");
                            process::exit(2);
                        };
                        rounds = val.parse().unwrap_or_else(|_| {
                            eprintln!("error: invalid --rounds '{val}'");
                            process::exit(2);
                        });
                        i += 1;
                    }
                    "--noise" => {
                        let Some(val) = args.get(i + 1) else {
                            eprintln!("error: --noise requires a float in [0.0, 1.0)");
                            process::exit(2);
                        };
                        noise_p = val.parse().unwrap_or_else(|_| {
                            eprintln!("error: invalid --noise '{val}'");
                            process::exit(2);
                        });
                        i += 1;
                    }
                    "--noise-model" => {
                        let Some(val) = args.get(i + 1) else {
                            eprintln!("error: --noise-model requires 'data' or 'circuit'");
                            process::exit(2);
                        };
                        noise_model = NoiseModel::parse(val).unwrap_or_else(|| {
                            eprintln!(
                                "error: unknown --noise-model '{val}' (expected 'data' or 'circuit')"
                            );
                            process::exit(2);
                        });
                        i += 1;
                    }
                    "--cnot-order" => {
                        let Some(val) = args.get(i + 1) else {
                            eprintln!("error: --cnot-order requires 'sequential' or 'scheduled'");
                            process::exit(2);
                        };
                        cnot_order = CnotOrder::parse(val).unwrap_or_else(|| {
                            eprintln!(
                                "error: unknown --cnot-order '{val}' (expected 'sequential' or 'scheduled')"
                            );
                            process::exit(2);
                        });
                        i += 1;
                    }
                    other => {
                        eprintln!("error: unknown option '{other}'");
                        process::exit(2);
                    }
                }
                i += 1;
            }

            let cfg = SurfaceCodeConfig {
                distance,
                rounds,
                noise_p,
                noise_model,
                cnot_order,
            };
            match generate_surface_stim(cfg) {
                Ok(stim) => print!("{stim}"),
                Err(err) => {
                    eprintln!("error: {err}");
                    process::exit(1);
                }
            }
        }
        "qec-resources" => {
            let mut query = ResourceQuery::default();
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--logical" => {
                        let Some(val) = args.get(i + 1) else {
                            eprintln!("error: --logical requires a positive integer");
                            process::exit(2);
                        };
                        query.logical_qubits = val.parse().unwrap_or_else(|_| {
                            eprintln!("error: invalid --logical '{val}'");
                            process::exit(2);
                        });
                        i += 1;
                    }
                    "--p" => {
                        let Some(val) = args.get(i + 1) else {
                            eprintln!("error: --p requires a float");
                            process::exit(2);
                        };
                        query.physical_error_rate = val.parse().unwrap_or_else(|_| {
                            eprintln!("error: invalid --p '{val}'");
                            process::exit(2);
                        });
                        i += 1;
                    }
                    "--target" => {
                        let Some(val) = args.get(i + 1) else {
                            eprintln!("error: --target requires a float");
                            process::exit(2);
                        };
                        query.target_logical_error_rate = val.parse().unwrap_or_else(|_| {
                            eprintln!("error: invalid --target '{val}'");
                            process::exit(2);
                        });
                        i += 1;
                    }
                    "--threshold" => {
                        let Some(val) = args.get(i + 1) else {
                            eprintln!("error: --threshold requires a float");
                            process::exit(2);
                        };
                        query.threshold_p = val.parse().unwrap_or_else(|_| {
                            eprintln!("error: invalid --threshold '{val}'");
                            process::exit(2);
                        });
                        i += 1;
                    }
                    other => {
                        eprintln!("error: unknown option '{other}'");
                        process::exit(2);
                    }
                }
                i += 1;
            }
            match format_resource_estimate(query) {
                Ok(report) => print!("{report}"),
                Err(err) => {
                    eprintln!("error: {err}");
                    process::exit(1);
                }
            }
        }
        "qec-uf-bench" => {
            let mut shots = 10_000usize;
            let mut seed = 42u64;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--shots" => {
                        let Some(val) = args.get(i + 1) else {
                            eprintln!("error: --shots requires a positive integer");
                            process::exit(2);
                        };
                        shots = val.parse().unwrap_or_else(|_| {
                            eprintln!("error: invalid --shots '{val}'");
                            process::exit(2);
                        });
                        i += 1;
                    }
                    "--seed" => {
                        let Some(val) = args.get(i + 1) else {
                            eprintln!("error: --seed requires an unsigned integer");
                            process::exit(2);
                        };
                        seed = val.parse().unwrap_or_else(|_| {
                            eprintln!("error: invalid --seed '{val}'");
                            process::exit(2);
                        });
                        i += 1;
                    }
                    other => {
                        eprintln!("error: unknown option '{other}'");
                        process::exit(2);
                    }
                }
                i += 1;
            }
            print!("{}", decoder::format_uf_benchmark(shots, seed));
        }
        "bench" => {
            let mut iterations = 100usize;
            if let Some(pos) = args.iter().position(|a| a == "--iterations") {
                let Some(val) = args.get(pos + 1) else {
                    eprintln!("error: --iterations requires a positive integer");
                    process::exit(2);
                };
                iterations = val.parse().unwrap_or_else(|_| {
                    eprintln!("error: invalid --iterations '{val}'");
                    process::exit(2);
                });
            }
            print!("{}", bench::run_benchmarks(iterations));
        }
        "qec-demo" => qec::run_demo(),
        "help" | "--help" | "-h" => print_help(),
        other => {
            eprintln!("unknown command: {other}");
            print_help();
            process::exit(2);
        }
    }
}
