//! First-order FTQC resource estimator for rotated planar surface codes.
//!
//! # Model & Assumptions (Analytical Approximation)
//! Uses the standard sub-threshold scaling estimate:
//! `p_L(d) ≈ C * (p / p_th)^((d + 1) / 2)`
//! with prefactor `C = 0.1` (default) and configurable threshold `p_th`
//! (default `0.0065`, matching QubitForge's empirical circuit-level sweep
//! region `p ∈ [0.005, 0.008]`).
//!
//! This is an **illustrative first-order estimator** for memory/overhead
//! planning; it does not yet include magic-state distillation factories,
//! lattice-surgery routing ancillas, or QEC-decoder back-pressure.

/// Inputs to the rotated surface-code FTQC resource estimator.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResourceQuery {
    pub logical_qubits: usize,
    pub target_logical_error_rate: f64,
    pub physical_error_rate: f64,
    pub threshold_p: f64,
    pub qec_cycle_us: f64,
}

impl Default for ResourceQuery {
    fn default() -> Self {
        Self {
            logical_qubits: 100,
            target_logical_error_rate: 1e-6,
            physical_error_rate: 1e-3,
            threshold_p: 0.0065,
            qec_cycle_us: 1200.0, // illustrative trapped-ion syndrome cycle (~4x 2Q + readout + reset)
        }
    }
}

/// Estimated physical resources for the smallest odd distance meeting the target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResourceEstimate {
    pub code_distance: usize,
    pub physical_per_logical: usize,
    pub total_physical_qubits: usize,
    pub estimated_p_l_per_logical: f64,
    pub estimated_total_p_l: f64,
    pub logical_cycle_duration_us: f64,
}

/// Estimate rotated surface-code resources using `p_L ≈ 0.1 * (p / p_th)^((d+1)/2)`.
pub fn estimate_surface_code_resources(q: ResourceQuery) -> Result<ResourceEstimate, String> {
    if q.logical_qubits == 0 {
        return Err("logical_qubits must be >= 1".to_string());
    }
    if !(0.0 < q.physical_error_rate && q.physical_error_rate < q.threshold_p) {
        return Err(format!(
            "physical_error_rate ({}) must be strictly between 0 and threshold_p ({})",
            q.physical_error_rate, q.threshold_p
        ));
    }
    if !(0.0 < q.target_logical_error_rate && q.target_logical_error_rate < 1.0) {
        return Err("target_logical_error_rate must be strictly between 0 and 1".to_string());
    }

    let ratio = q.physical_error_rate / q.threshold_p;
    let prefactor = 0.1f64;

    for d in (3..=99).step_by(2) {
        let exp = ((d + 1) / 2) as i32;
        let p_l = prefactor * ratio.powi(exp);
        let total_p_l = p_l * (q.logical_qubits as f64);
        if total_p_l <= q.target_logical_error_rate {
            let physical_per_logical = 2 * d * d - 1;
            return Ok(ResourceEstimate {
                code_distance: d,
                physical_per_logical,
                total_physical_qubits: physical_per_logical * q.logical_qubits,
                estimated_p_l_per_logical: p_l,
                estimated_total_p_l: total_p_l,
                logical_cycle_duration_us: (d as f64) * q.qec_cycle_us,
            });
        }
    }

    Err("no odd distance d <= 99 satisfies the target logical error rate".to_string())
}

/// Format a [`ResourceEstimate`] report for CLI output.
pub fn format_resource_estimate(q: ResourceQuery) -> Result<String, String> {
    let e = estimate_surface_code_resources(q)?;
    Ok(format!(
        "\
QubitForge First-Order FTQC Resource Estimate (rotated surface code)
NOTE: Analytical scaling p_L ~ 0.1 * (p / p_th)^((d+1)/2); excludes magic-state factories.

  logical qubits        : {}
  physical error rate p : {:.5}
  assumed threshold p_th: {:.5}
  target total p_L      : {:.2e}
  QEC cycle time (us)   : {:.1}
  -----------------------------------------
  required distance d   : {}
  physical / logical    : {}  (data={}, ancilla={})
  total physical qubits : {}
  est. p_L / logical    : {:.2e}
  est. total p_L        : {:.2e}
  logical cycle (ms)    : {:.2}
",
        q.logical_qubits,
        q.physical_error_rate,
        q.threshold_p,
        q.target_logical_error_rate,
        q.qec_cycle_us,
        e.code_distance,
        e.physical_per_logical,
        e.code_distance * e.code_distance,
        e.code_distance * e.code_distance - 1,
        e.total_physical_qubits,
        e.estimated_p_l_per_logical,
        e.estimated_total_p_l,
        e.logical_cycle_duration_us / 1000.0
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_odd_distance_meeting_target() {
        let est = estimate_surface_code_resources(ResourceQuery::default()).unwrap();
        assert!(est.code_distance >= 3 && est.code_distance % 2 == 1);
        assert!(est.estimated_total_p_l <= ResourceQuery::default().target_logical_error_rate);
        assert_eq!(est.physical_per_logical, 2 * est.code_distance * est.code_distance - 1);
    }

    #[test]
    fn rejects_physical_rate_above_threshold() {
        let q = ResourceQuery {
            physical_error_rate: 0.01,
            threshold_p: 0.0065,
            ..Default::default()
        };
        assert!(estimate_surface_code_resources(q).is_err());
    }
}
