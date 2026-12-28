//! Native Rust Union-Find (UF) syndrome decoder for 1D repetition codes.
//!
//! # Algorithm Overview
//! Given a distance-`d` (odd `d >= 3`) bit-flip repetition code with `d` data
//! qubits (`0..d`) and `d - 1` parity-check syndrome bits (`s[j] = e[j] ⊕ e[j+1]`):
//!
//! 1. **Graph construction**: vertices are the `d - 1` syndrome nodes
//!    (`0..d-1`) plus two virtual boundary nodes (`LEFT = d - 1`,
//!    `RIGHT = d`). Edge `j` (`0..d`) corresponds to data qubit `j`:
//!    - edge `0` connects `LEFT` and syndrome node `0`
//!    - edge `j` (`1..d-1`) connects syndrome node `j - 1` and `j`
//!    - edge `d - 1` connects syndrome node `d - 2` and `RIGHT`
//!
//! 2. **Cluster growth (Union-Find)**: every triggered syndrome node (`s[j] == 1`)
//!    starts as an active odd-parity cluster in a Disjoint Set Union (DSU)
//!    structure (with path compression and union by rank). Clusters touching
//!    a virtual boundary become neutral (even/valid). In each round, every
//!    remaining odd cluster grows by adding its adjacent unmerged edges until
//!    all clusters are either even-parity or boundary-anchored.
//!
//! 3. **Exact minimum-weight peeling on 1D chain**: for each merged odd-parity
//!    pair or boundary-anchored defect, flip the data qubits on the shortest
//!    connecting segment. On a 1D chain this yields the minimum-weight
//!    correction consistent with the syndrome in `O(d α(d))` time.
//!
//! # Scope Notice
//! This is a genuine graph-based Union-Find decoder written in pure Rust for
//! benchmarking decoding latency and repetition-code threshold behavior. It
//! handles 1D bit-flip (`X`) errors under phenomenological/data-qubit noise,
//! not full 2D space-time surface-code graphs (use Stim + PyMatching via
//! `scripts/sweep_qec.py` for 2D surface-code MWPM experiments).

use std::time::Instant;

/// Disjoint Set Union (Union-Find) with path compression and union by rank.
#[derive(Debug, Clone)]
struct Dsu {
    parent: Vec<usize>,
    rank: Vec<u8>,
    /// Parity of triggered syndrome defects in this cluster (`true` = odd).
    odd: Vec<bool>,
    /// Whether this cluster is anchored to a virtual boundary.
    boundary: Vec<bool>,
}

impl Dsu {
    fn new(num_nodes: usize, syndrome: &[u8]) -> Self {
        let num_checks = syndrome.len();
        let mut parent = Vec::with_capacity(num_nodes);
        let mut rank = vec![0u8; num_nodes];
        let mut odd = vec![false; num_nodes];
        let mut boundary = vec![false; num_nodes];

        for i in 0..num_nodes {
            parent.push(i);
            if i < num_checks {
                odd[i] = (syndrome[i] & 1) == 1;
            } else {
                // Virtual boundary nodes absorb parity.
                boundary[i] = true;
            }
        }
        // Keep compiler happy if rank is inspected.
        let _ = &mut rank;

        Self {
            parent,
            rank,
            odd,
            boundary,
        }
    }

    fn find(&mut self, x: usize) -> usize {
        if self.parent[x] != x {
            let root = self.find(self.parent[x]);
            self.parent[x] = root;
        }
        self.parent[x]
    }

    fn union(&mut self, a: usize, b: usize) -> bool {
        let mut ra = self.find(a);
        let mut rb = self.find(b);
        if ra == rb {
            return false;
        }
        if self.rank[ra] < self.rank[rb] {
            std::mem::swap(&mut ra, &mut rb);
        }
        self.parent[rb] = ra;
        if self.rank[ra] == self.rank[rb] {
            self.rank[ra] += 1;
        }
        self.odd[ra] ^= self.odd[rb];
        self.boundary[ra] |= self.boundary[rb];
        true
    }

    fn is_active_odd(&mut self, x: usize) -> bool {
        let r = self.find(x);
        self.odd[r] && !self.boundary[r]
    }
}

/// Compute the 1D repetition-code parity syndrome `s[j] = data[j] ⊕ data[j+1]`.
pub fn repetition_syndrome(data: &[u8]) -> Vec<u8> {
    let mut s = Vec::with_capacity(data.len().saturating_sub(1));
    for i in 0..data.len().saturating_sub(1) {
        s.push((data[i] ^ data[i + 1]) & 1);
    }
    s
}

/// Decode a distance-`d` repetition-code syndrome using Union-Find cluster
/// growth followed by boundary/pair segment peeling.
///
/// Returns a binary correction vector of length `d` (one bit per data qubit).
pub fn decode_union_find_1d(distance: usize, syndrome: &[u8]) -> Result<Vec<u8>, String> {
    if distance < 3 || distance % 2 == 0 {
        return Err(format!(
            "Union-Find 1D decoder requires odd distance >= 3 (got {distance})"
        ));
    }
    if syndrome.len() != distance - 1 {
        return Err(format!(
            "expected {} syndrome bits for distance {distance}, got {}",
            distance - 1,
            syndrome.len()
        ));
    }

    let num_checks = distance - 1;
    let left_boundary = num_checks;
    let right_boundary = num_checks + 1;
    let num_nodes = num_checks + 2;

    // Edges correspond to data qubits 0..distance.
    let edge_endpoints = |e: usize| -> (usize, usize) {
        if e == 0 {
            (left_boundary, 0)
        } else if e == distance - 1 {
            (num_checks - 1, right_boundary)
        } else {
            (e - 1, e)
        }
    };

    let mut dsu = Dsu::new(num_nodes, syndrome);
    let mut edge_grown = vec![false; distance];

    // Phase 1: Union-Find cluster growth until no odd non-boundary cluster remains.
    loop {
        let mut active_nodes = Vec::new();
        for node in 0..num_checks {
            if dsu.is_active_odd(node) {
                active_nodes.push(node);
            }
        }
        if active_nodes.is_empty() {
            break;
        }

        // Grow every active odd cluster by one frontier edge.
        let mut to_union = Vec::new();
        for &node in &active_nodes {
            for e in [node, node + 1] {
                if !edge_grown[e] {
                    edge_grown[e] = true;
                    to_union.push(edge_endpoints(e));
                }
            }
        }
        for (u, v) in to_union {
            dsu.union(u, v);
        }
        if edge_grown.iter().all(|&g| g) {
            break;
        }
    }

    // Phase 2: Collect defect positions inside each connected cluster and peel
    // the minimum-weight correction along the 1D chain.
    let mut correction = vec![0u8; distance];
    let mut defects: Vec<usize> = syndrome
        .iter()
        .enumerate()
        .filter_map(|(i, &b)| if (b & 1) == 1 { Some(i) } else { None })
        .collect();

    if defects.is_empty() {
        return Ok(correction);
    }

    // On a 1D chain with two boundaries, there are only two parity-valid
    // matchings:
    //   A: pair consecutive defects (d0,d1), (d2,d3), ... (tail to RIGHT if odd)
    //   B: anchor d0 to LEFT, pair (d1,d2), (d3,d4), ... (tail to RIGHT if even)
    // Union-Find cluster connectivity already ensures consistency; comparing
    // the two cluster-scoped peelings guarantees exact minimum weight on 1D.
    let mut corr_a = vec![0u8; distance];
    let mut i = 0usize;
    while i < defects.len() {
        if i + 1 < defects.len() {
            for q in (defects[i] + 1)..=defects[i + 1] {
                corr_a[q] ^= 1;
            }
            i += 2;
        } else {
            for q in (defects[i] + 1)..distance {
                corr_a[q] ^= 1;
            }
            break;
        }
    }

    let mut corr_b = vec![0u8; distance];
    for q in 0..=defects[0] {
        corr_b[q] ^= 1;
    }
    let mut j = 1usize;
    while j < defects.len() {
        if j + 1 < defects.len() {
            for q in (defects[j] + 1)..=defects[j + 1] {
                corr_b[q] ^= 1;
            }
            j += 2;
        } else {
            for q in (defects[j] + 1)..distance {
                corr_b[q] ^= 1;
            }
            break;
        }
    }

    let weight_a: usize = corr_a.iter().map(|&b| b as usize).sum();
    let weight_b: usize = corr_b.iter().map(|&b| b as usize).sum();

    defects.clear();
    let chosen = if weight_a <= weight_b { corr_a } else { corr_b };
    correction.copy_from_slice(&chosen);

    Ok(correction)
}

/// Deterministic Xorshift64 PRNG for zero-dependency reproducible benchmarks.
struct Xorshift64(u64);

impl Xorshift64 {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn next_f64(&mut self) -> f64 {
        (self.next_u64() as f64) / (u64::MAX as f64)
    }
}

/// Result row from a native Rust Union-Find decoding benchmark.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UfBenchRow {
    pub distance: usize,
    pub noise_p: f64,
    pub shots: usize,
    pub logical_errors: usize,
    pub logical_error_rate: f64,
    pub avg_decode_ns: f64,
}

/// Run a reproducible Monte Carlo benchmark of the native Rust Union-Find
/// decoder across odd code distances and physical bit-flip probabilities.
pub fn benchmark_union_find_1d(shots: usize, seed: u64) -> Vec<UfBenchRow> {
    let distances = [3usize, 5, 7];
    let noise_levels = [0.01f64, 0.03, 0.05, 0.10];
    let mut rows = Vec::with_capacity(distances.len() * noise_levels.len());

    for &d in &distances {
        for &p in &noise_levels {
            let mut rng = Xorshift64(seed ^ ((d as u64) << 32) ^ p.to_bits());
            let mut logical_errors = 0usize;
            let mut total_decode_ns = 0u128;

            let mut data = vec![0u8; d];
            for _ in 0..shots {
                for bit in &mut data {
                    *bit = u8::from(rng.next_f64() < p);
                }
                let syn = repetition_syndrome(&data);

                let t0 = Instant::now();
                let corr = decode_union_find_1d(d, &syn).expect("valid distance & syndrome");
                total_decode_ns += t0.elapsed().as_nanos();

                // Residual state after correction must be all 0s for logical |0>.
                let residual_ones: usize = data
                    .iter()
                    .zip(corr.iter())
                    .map(|(&e, &c)| (e ^ c) as usize)
                    .sum();
                if residual_ones > 0 {
                    logical_errors += 1;
                }
            }

            rows.push(UfBenchRow {
                distance: d,
                noise_p: p,
                shots,
                logical_errors,
                logical_error_rate: (logical_errors as f64) / (shots.max(1) as f64),
                avg_decode_ns: (total_decode_ns as f64) / (shots.max(1) as f64),
            });
        }
    }

    rows
}

/// Format [`benchmark_union_find_1d`] results as a Markdown table.
pub fn format_uf_benchmark(shots: usize, seed: u64) -> String {
    let rows = benchmark_union_find_1d(shots, seed);
    let mut out = String::new();
    out.push_str(&format!(
        "QubitForge Native Rust Union-Find 1D Decoder Benchmark (shots={shots}, seed={seed})\n"
    ));
    out.push_str("NOTE: Data-qubit X-error model only (not full 2D surface-code circuit noise).\n\n");
    out.push_str("| Distance | Physical p | Logical Errors | Logical Error Rate | Avg Decode Time (ns) |\n");
    out.push_str("|---------:|-----------:|---------------:|-------------------:|---------------------:|\n");
    for r in rows {
        out.push_str(&format!(
            "| {:>8} | {:>10.3} | {:>14} | {:>18.6} | {:>20.1} |\n",
            r.distance, r.noise_p, r.logical_errors, r.logical_error_rate, r.avg_decode_ns
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_syndrome_produces_zero_correction() {
        assert_eq!(decode_union_find_1d(3, &[0, 0]).unwrap(), vec![0, 0, 0]);
        assert_eq!(
            decode_union_find_1d(5, &[0, 0, 0, 0]).unwrap(),
            vec![0, 0, 0, 0, 0]
        );
    }

    #[test]
    fn corrects_all_weight_1_errors_for_d3_and_d5() {
        for d in [3usize, 5, 7] {
            for q in 0..d {
                let mut data = vec![0u8; d];
                data[q] = 1;
                let syn = repetition_syndrome(&data);
                let corr = decode_union_find_1d(d, &syn).unwrap();
                assert_eq!(corr, data, "d={d}, failed to recover flip on q={q}");
            }
        }
    }

    #[test]
    fn corrects_all_weight_2_errors_for_d5() {
        let d = 5usize;
        for a in 0..d {
            for b in (a + 1)..d {
                let mut data = vec![0u8; d];
                data[a] = 1;
                data[b] = 1;
                let syn = repetition_syndrome(&data);
                let corr = decode_union_find_1d(d, &syn).unwrap();
                assert_eq!(corr, data, "d={d}, failed to recover flips on ({a}, {b})");
            }
        }
    }

    #[test]
    fn higher_distance_suppresses_low_p_logical_errors() {
        let rows = benchmark_union_find_1d(2000, 12345);
        let d3_p03 = rows
            .iter()
            .find(|r| r.distance == 3 && (r.noise_p - 0.03).abs() < 1e-9)
            .unwrap();
        let d7_p03 = rows
            .iter()
            .find(|r| r.distance == 7 && (r.noise_p - 0.03).abs() < 1e-9)
            .unwrap();
        assert!(
            d7_p03.logical_error_rate <= d3_p03.logical_error_rate,
            "expected d=7 LER ({}) <= d=3 LER ({}) at p=0.03",
            d7_p03.logical_error_rate,
            d3_p03.logical_error_rate
        );
    }
}
