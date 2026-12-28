#!/usr/bin/env python3
"""Sweep logical error rate and decoder runtime using Stim + PyMatching.

Generates reproducible CSV and Markdown reports across odd code distances
(default: 3, 5, 7) and physical noise probabilities for either the bit-flip
repetition code or the rotated planar surface code (memory-Z).

Usage:
  python3 scripts/sweep_qec.py --code repetition --shots 10000
  python3 scripts/sweep_qec.py --code surface --shots 10000 --out qec_sweep.csv

Requires real `stim` and `pymatching` packages (`pip install stim pymatching`).
This script never fabricates simulation results.
"""

from __future__ import annotations

import argparse
import csv
import subprocess
import sys
import time


def parse_args() -> argparse.Namespace:
    p = argparse.ArgumentParser(description="Sweep Stim + PyMatching QEC experiments.")
    p.add_argument(
        "--code",
        choices=["repetition", "surface"],
        default="surface",
        help="QEC code family to evaluate (default: surface).",
    )
    p.add_argument(
        "--distances",
        default="3,5,7",
        help="Comma-separated odd code distances (default: 3,5,7).",
    )
    p.add_argument(
        "--probs",
        default="0.001,0.003,0.005,0.01",
        help="Comma-separated physical error rates (default: 0.001,0.003,0.005,0.01).",
    )
    p.add_argument(
        "--shots",
        type=int,
        default=10_000,
        help="Monte Carlo shots per (distance, p) point (default: 10000).",
    )
    p.add_argument(
        "--seed",
        type=int,
        default=42,
        help="Random seed for deterministic sampling (default: 42).",
    )
    p.add_argument(
        "--out",
        default="",
        help="Optional CSV output path.",
    )
    p.add_argument(
        "--noise-model",
        choices=["data", "circuit"],
        default="data",
        help="Noise model for surface code (default: data).",
    )
    p.add_argument(
        "--cnot-order",
        choices=["sequential", "scheduled"],
        default="sequential",
        help="CNOT ordering for surface code (default: sequential).",
    )
    return p.parse_args()


def generate_circuit(
    code: str,
    distance: int,
    rounds: int,
    prob: float,
    noise_model: str,
    cnot_order: str,
) -> str:
    subcmd = "qec-stim" if code == "repetition" else "qec-surface-stim"
    cmd = [
        "cargo",
        "run",
        "--quiet",
        "--",
        subcmd,
        "--distance",
        str(distance),
        "--rounds",
        str(rounds),
        "--noise",
        str(prob),
    ]
    if code == "surface":
        cmd.extend(["--noise-model", noise_model, "--cnot-order", cnot_order])
    res = subprocess.run(cmd, check=True, capture_output=True, text=True)
    return res.stdout


def main() -> int:
    args = parse_args()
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

    distances = [int(x.strip()) for x in args.distances.split(",") if x.strip()]
    probs = [float(x.strip()) for x in args.probs.split(",") if x.strip()]

    rows = []
    label = f"{args.code}, noise={args.noise_model}" if args.code == "surface" else args.code
    print(f"# QubitForge QEC Sweep ({label}, shots={args.shots}, seed={args.seed})\n")
    print("| Distance | Rounds | Physical p | Logical Errors | Logical Error Rate | Decode (ms) |")
    print("|---------:|-------:|-----------:|---------------:|-------------------:|------------:|")

    for d in distances:
        rounds = d
        for p in probs:
            text = generate_circuit(args.code, d, rounds, p, args.noise_model, args.cnot_order)
            circuit = stim.Circuit(text)
            dem = circuit.detector_error_model(decompose_errors=True)
            matcher = pymatching.Matching.from_detector_error_model(dem)
            sampler = circuit.compile_detector_sampler(seed=args.seed + d * 100)
            det, obs = sampler.sample(shots=args.shots, separate_observables=True)

            t0 = time.perf_counter()
            preds = matcher.decode_batch(det)
            decode_ms = (time.perf_counter() - t0) * 1000.0

            errs = int((preds != obs).any(axis=1).sum())
            ler = errs / args.shots
            rows.append((args.code, d, rounds, p, args.shots, errs, ler, decode_ms))
            print(
                f"| {d:>8} | {rounds:>6} | {p:>10.4f} | {errs:>14} | {ler:>18.6f} | {decode_ms:>11.3f} |"
            )

    if args.out:
        with open(args.out, "w", newline="", encoding="utf-8") as f:
            writer = csv.writer(f)
            writer.writerow(
                [
                    "code",
                    "distance",
                    "rounds",
                    "physical_p",
                    "shots",
                    "logical_errors",
                    "logical_error_rate",
                    "decode_ms",
                ]
            )
            writer.writerows(rows)
        print(f"\nSaved CSV to {args.out}")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
