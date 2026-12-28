# QubitForge

An extensible, zero-dependency Rust quantum compiler targeting circuit optimization, quantum error correction (QEC), simulation interoperability, and future hardware backends.

> **Scope notice**: QubitForge is a compiler foundation and research prototype. It emits OpenQASM 2.0, OpenQASM 3.0 (with single-bit classical feed-forward `if`), Stim (strictly Clifford/stabilizer subset only), and a **vendor-neutral abstract trapped-ion schedule** (modeling zoned connectivity, shuttling, cooling, timing, and fidelity without inventing any proprietary ISA). It also includes a multi-round bit-flip repetition-code Stim circuit generator with a Python/PyMatching interop script (`scripts/run_stim_pymatching.py`), a pedagogical 3-bit classical decoder, and a small exact statevector verifier (capped at 8 qubits) for optimizer equivalence testing.

## Compiler Pipeline

```text
Quantum DSL
  → Lexer (tokens + source spans)
  → Parser (AST + error recovery)
  → Semantic Analysis (typed IDs, bounds, arity, measurement warnings)
  → Quantum IR (logical qubits/clbits, metadata, connectivity, stats)
  → Optimization Passes (rotation fusion, identity elimination, inverse cancellation)
  → Backend Code Generation (OpenQASM 2.0)
```

## Module Layout

- `src/diagnostics/` — source `Span`, `Severity`, and structured `Diagnostic` rendering with carets.
- `src/lexer/` — tokenizer for the QubitForge DSL with full span tracking.
- `src/ast/` — syntax tree types representing parsed programs.
- `src/parser/` — line-oriented parser with multi-error recovery.
- `src/semantic/` — validation and AST-to-IR lowering (`QubitId` / `ClbitId` safety, arity, parameters, measurement-dependency warnings).
- `src/ir/` — logical `QuantumIr`, `Operation`, `ClassicalCondition`, `Connectivity`, and ASAP `CircuitStats`.
- `src/optimizer/` — extensible `OptimizationPass` / `PassManager` pipeline with mathematically justified passes.
- `src/simulator/` — small pure-Rust exact statevector helper (≤ 8 qubits) for proving unitary equivalence of optimizer passes.
- `src/qec/` — pedagogical 3-bit classical bit-flip decoder, native Rust Union-Find 1D decoder (`decoder`), `repetition` multi-round quantum Z-basis syndrome extraction, and `surface` rotated planar surface-code (memory-Z) Stim circuit generator with verified stabilizer commutation.
- `src/bench.rs` — reproducible compiler benchmark runner (`qubitforge bench`).
- `src/backend/` — `Backend` trait, `TargetBackend`, deterministic `openqasm2`, `openqasm3`, Clifford-only `stim`, and abstract `trapped_ion` / `distributed-ion` emitters.
- `scripts/run_stim_pymatching.py` — reproducible Stim detector-error-model sampling + PyMatching MWPM decoding script (requires `pip install stim pymatching`).
- `scripts/sweep_qec.py` — parameter sweep over `d = 3, 5, 7` and physical error rates `p` with optional CSV export (requires `pip install stim pymatching`).

## Supported DSL

```text
qubits <N>
H <q> | X <q> | Y <q> | Z <q> | S <q> | SDG <q> | T <q> | TDG <q>
RX(<angle>) <q> | RY(<angle>) <q> | RZ(<angle>) <q>
CNOT <c> <t> | CZ <a> <b> | SWAP <a> <b>
MEASURE <q> | RESET <q> | BARRIER [q1 q2 ...]
IF c[<bit>] == <0|1> <gate-or-measure>
REPEAT <count> { <statements...> }
```

Comments begin with `#` and extend to the end of the line. Rotation angles accept floating-point literals, integers, or `pi`.

## Build, Run, and Test

```bash
cargo test
cargo run -- compile examples/bell.qf
cargo run -- compile examples/bell.qf --backend stim
cargo run -- compile examples/opt_demo.qf --opt --stats
cargo run -- compile examples/feedforward.qf --backend openqasm3
cargo run -- compile examples/repeat_demo.qf --decompose --opt --backend openqasm3 --stats
cargo run -- compile examples/ghz4.qf --backend trapped-ion
cargo run -- compile examples/ghz4.qf --backend distributed-ion
cargo run -- qec-stim --distance 3 --rounds 3 --noise 0.01
cargo run -- qec-surface-stim --distance 3 --rounds 3 --noise 0.005
cargo run -- qec-surface-stim --distance 3 --rounds 3 --noise 0.005 --noise-model circuit
cargo run --release -- qec-uf-bench --shots 10000 --seed 42
cargo run -- bench --iterations 200
cargo run -- qec-demo
```

No external Rust dependencies are required.

## Optimization Correctness

Every pass in `src/optimizer/` is strictly conservative and respects barriers, measurements, resets, and classical conditions:

- **Identity Elimination**: removes `R_P(θ)` when `θ ≡ 0 (mod 2π)`, since `R_P(2kπ) = (-1)^k I` (equal to identity up to unobservable global phase).
- **Rotation Fusion**: merges consecutive same-axis rotations on the same qubit via `R_P(θ_1) R_P(θ_2) = R_P(θ_1 + θ_2)`.
- **Adjacent Inverse Cancellation**: cancels involutory pairs (`H·H`, `X·X`, `Y·Y`, `Z·Z`, `CNOT·CNOT`, `CZ·CZ`, `SWAP·SWAP`) and adjoint pairs (`S·SDG`, `T·TDG`). Matches are allowed across strictly disjoint qubits because `(A ⊗ I)(I ⊗ B) = (I ⊗ B)(A ⊗ I)`, and are blocked by any overlapping gate, barrier, measurement, or reset.

See [docs/architecture.md](docs/architecture.md) for detailed design notes and roadmap.

## Limitations

- Single-register OpenQASM 2.0 emission only; classical feed-forward conditions (`if`) are modeled in the IR but not yet parsed or emitted.
- The 3-bit repetition code in `src/qec/` models classical bit-flip (`X`) errors only; it does not correct phase-flip (`Z`) errors and is not fault-tolerant QEC.
- The statevector helper in `src/simulator/` is strictly for small-circuit unitary equivalence testing (max 8 qubits), not large-scale or stabilizer simulation.
- No Stim export, PyMatching decoding, OpenQASM 3.0 backend, or trapped-ion hardware backend is implemented yet.
