//! Code generation backends for QubitForge.
//!
//! Currently implemented:
//! - [`openqasm2::OpenQasm2Backend`] — deterministic OpenQASM 2.0 emission.
//! - [`openqasm3::OpenQasm3Backend`] — deterministic OpenQASM 3.0 emission
//!   (with classical feed-forward `if`).
//! - [`stim::StimBackend`] — Stim stabilizer-circuit export (Clifford subset only).
//! - [`trapped_ion::TrappedIonBackend`] — abstract, vendor-neutral trapped-ion
//!   schedule representation (shuttling, cooling, timing, fidelity modeling).

pub mod openqasm2;
pub mod openqasm3;
pub mod stim;
pub mod trapped_ion;

use crate::ir::QuantumIr;

/// Selectable output target for compilation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TargetBackend {
    #[default]
    OpenQasm2,
    OpenQasm3,
    Stim,
    TrappedIon,
    DistributedIon,
}

impl TargetBackend {
    pub fn parse(name: &str) -> Option<Self> {
        match name.to_ascii_lowercase().as_str() {
            "openqasm2" | "qasm2" => Some(Self::OpenQasm2),
            "openqasm3" | "qasm3" => Some(Self::OpenQasm3),
            "stim" => Some(Self::Stim),
            "trapped-ion" | "trapped_ion" | "ion" => Some(Self::TrappedIon),
            "distributed-ion" | "distributed_ion" | "multi-qpu" => Some(Self::DistributedIon),
            _ => None,
        }
    }
}

/// Common trait implemented by compiler code-generation backends.
pub trait Backend {
    fn name(&self) -> &'static str;
    fn emit(&self, ir: &QuantumIr) -> Result<String, String>;
}
