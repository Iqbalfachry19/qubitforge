#!/usr/bin/env python3
"""Run Stim simulation and PyMatching MWPM decoding on a QubitForge circuit.

Usage:
  cargo run --quiet -- qec-stim --distance 3 --rounds 3 --noise 0.01 | \\
      python3 scripts/run_stim_pymatching.py --shots 10000

  python3 scripts/run_stim_pymatching.py --input path/to/circuit.stim --shots 10000

This script requires real `stim` and `pymatching` packages. It will never
fabricate simulation results when those dependencies are unavailable.
"""

from __future__ import annotations

import argparse
import sys
import time


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Simulate a QubitForge Stim circuit and decode with PyMatching MWPM."
    )
    parser.add_argument(
        "--input",
        help="Path to a .stim file (reads from stdin if omitted).",
    )
    parser.add_argument(
        "--shots",
        type=int,
        default=10_000,
        help="Number of Monte Carlo shots to sample (default: 10000).",
    )
    parser.add_argument(
        "--seed",
        type=int,
        default=42,
        help="Random seed for reproducible sampling (default: 42).",
    )
    args = parser.parse_args()

    try:
        import stim  # type: ignore
        import pymatching  # type: ignore
    except ImportError as exc:
        print(
            f"missing optional dependency: {exc.name}\n"
            "Install with: pip install stim pymatching",
            file=sys.stderr,
        )
        return 2

    if args.input:
        with open(args.input, "r", encoding="utf-8") as f:
            circuit_text = f.read()
    else:
        circuit_text = sys.stdin.read()

    circuit = stim.Circuit(circuit_text)
    dem = circuit.detector_error_model(decompose_errors=True)
    matcher = pymatching.Matching.from_detector_error_model(dem)

    sampler = circuit.compile_detector_sampler(seed=args.seed)
    det_events, obs_flips = sampler.sample(
        shots=args.shots, separate_observables=True
    )

    t0 = time.perf_counter()
    predictions = matcher.decode_batch(det_events)
    decode_ms = (time.perf_counter() - t0) * 1000.0

    logical_errors = int((predictions != obs_flips).any(axis=1).sum())
    ler = logical_errors / args.shots

    print(f"shots            : {args.shots}")
    print(f"seed             : {args.seed}")
    print(f"logical errors   : {logical_errors}")
    print(f"logical error rt : {ler:.6f}")
    print(f"decode time (ms) : {decode_ms:.3f}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
