//! QubitForge — extensible Rust-based quantum compiler library.
//!
//! Compilation pipeline:
//! `DSL -> Lexer -> Parser -> AST -> Semantic Analysis -> Quantum IR -> Optimizer -> Backend`

pub mod ast;
pub mod backend;
pub mod bench;
pub mod diagnostics;
pub mod ir;
pub mod lexer;
pub mod optimizer;
pub mod parser;
pub mod qec;
pub mod semantic;
pub mod simulator;

use crate::backend::TargetBackend;
use crate::diagnostics::Diagnostic;
use crate::ir::{CircuitStats, QuantumIr};
use crate::optimizer::{BasisDecomposePass, OptimizationPass, PassReport};

/// Options controlling compilation passes and target backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CompileOptions {
    pub optimize: bool,
    pub decompose: bool,
    pub backend: TargetBackend,
}

/// Full compilation artifact returned by [`compile_with_options`] / [`compile_pipeline`].
#[derive(Debug, Clone)]
pub struct CompileResult {
    pub qasm: String,
    pub ir: QuantumIr,
    pub stats_before: CircuitStats,
    pub stats_after: CircuitStats,
    pub warnings: Vec<Diagnostic>,
    pub pass_reports: Vec<PassReport>,
}

/// Compile QubitForge DSL source with explicit options.
pub fn compile_with_options(
    source: &str,
    options: CompileOptions,
) -> Result<CompileResult, Vec<Diagnostic>> {
    let tokens = lexer::lex(source)?;
    let ast = parser::parse(&tokens)?;
    let sem = semantic::analyze(&ast)?;
    let stats_before = sem.ir.stats();

    let mut current_ir = sem.ir;
    let mut pass_reports = Vec::new();

    if options.decompose {
        let (decomposed, report) = BasisDecomposePass.run(&current_ir);
        pass_reports.push(report);
        current_ir = decomposed;
    }

    if options.optimize {
        let (optimized, mut reports) = optimizer::optimize(&current_ir);
        pass_reports.append(&mut reports);
        current_ir = optimized;
    }

    let stats_after = current_ir.stats();

    let qasm = match options.backend {
        TargetBackend::OpenQasm2 => backend::openqasm2::emit(&current_ir),
        TargetBackend::OpenQasm3 => backend::openqasm3::emit(&current_ir),
        TargetBackend::Stim => backend::stim::emit(&current_ir),
        TargetBackend::TrappedIon => backend::trapped_ion::emit(&current_ir),
        TargetBackend::DistributedIon => backend::trapped_ion::emit_distributed(&current_ir),
    }
    .map_err(|msg| vec![Diagnostic::error("E300", msg, None)])?;

    Ok(CompileResult {
        qasm,
        ir: current_ir,
        stats_before,
        stats_after,
        warnings: sem.warnings,
        pass_reports,
    })
}

/// Compile QubitForge DSL source through all pipeline stages to OpenQASM 2.0.
pub fn compile_pipeline(source: &str, optimize: bool) -> Result<CompileResult, Vec<Diagnostic>> {
    compile_with_options(
        source,
        CompileOptions {
            optimize,
            decompose: false,
            backend: TargetBackend::OpenQasm2,
        },
    )
}

/// Convenience helper returning only the emitted OpenQASM 2.0 string.
pub fn compile(source: &str, should_optimize: bool) -> Result<String, Vec<Diagnostic>> {
    compile_pipeline(source, should_optimize).map(|r| r.qasm)
}
