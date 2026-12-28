# QubitForge Architecture & Design Notes

## 1. Design Principles

1. **Ownership of the IR**: QubitForge defines its own typed `QuantumIr` rather than treating OpenQASM as an internal representation. OpenQASM 2.0 is solely an output backend.
2. **Type-safe Identifiers**: `QubitId(usize)` and `ClbitId(usize)` are distinct newtypes so qubit and classical-bit indices cannot be confused at compile time.
3. **Structured Diagnostics**: Every lexical, syntactic, and semantic error carries a stable code (`E001`–`E300`, warnings `W201`–`W202`), message, and source `Span` for caret-underlined rendering.
4. **Deterministic Output**: IR ordering, angle normalization, and backend formatting are deterministic across runs.
5. **Zero External Dependencies**: The compiler core relies solely on the Rust standard library.

## 2. Diagnostic Codes

| Code | Stage | Meaning |
|------|-------|---------|
| `E001`–`E004` | Lexer | Malformed numeric literal, unexpected character, or bare `=` |
| `E101`–`E112` | Parser | Syntax error, invalid `IF` / `REPEAT` form, unclosed block, or unknown/unsupported instruction |
| `E200`–`E202` | Semantic | Missing, non-positive, or duplicate/nested `qubits N` declaration |
| `E203`–`E211` | Semantic | Out-of-range qubit/clbit, bad arity/parameter count, non-finite angle, duplicate operands, zero `REPEAT` count, unsupported nested `IF` |
| `W201`–`W203` | Semantic | Gate or repeated measurement on a measured qubit without `RESET`, or `IF` reading an unmeasured classical bit |
| `E300` | Backend | Operation unsupported by the target backend |

## 3. Mathematical Basis for Optimization Passes

1. **Pauli Rotation Identity** (`identity-elimination`):
   For `P ∈ {X, Y, Z}`,
   `R_P(θ) = exp(-i θ P / 2) = cos(θ/2) I - i sin(θ/2) P`.
   When `θ = 2kπ` (`k ∈ ℤ`), `R_P(2kπ) = (-1)^k I`, which is equivalent to the identity gate up to global phase.

2. **Single-Axis Rotation Fusion** (`rotation-fusion`):
   Since `P` commutes with itself,
   `R_P(θ_1) R_P(θ_2) = exp(-i (θ_1 + θ_2) P / 2) = R_P(θ_1 + θ_2)`.

3. **Inverse Pair Cancellation** (`adjacent-inverse-cancellation`):
   - Involutions: `H² = X² = Y² = Z² = CNOT² = CZ² = SWAP² = I`.
   - Adjoints: `S · S† = S† · S = T · T† = T† · T = I`.
   - Disjoint-qubit commutation: `(A ⊗ I)(I ⊗ B) = (I ⊗ B)(A ⊗ I)`.
   - Barriers, measurements, resets, and classical conditions act as strict optimization fences.

4. **Basis Decomposition** (`basis-decompose`, opt-in via `--decompose`):
   - `CZ(a, b) = (I ⊗ H) · CNOT(a, b) · (I ⊗ H)` (since `H Z H = X`).
   - `SWAP(a, b) = CNOT(a, b) · CNOT(b, a) · CNOT(a, b)`.
   - Conditional gates are left untouched to preserve classical feed-forward semantics.

## 4. Planned Milestones

1. **Milestone 1 (Done)**: Modular compiler pipeline, typed IR, semantic validation, optimizer passes, OpenQASM 2.0 backend, and exact statevector verifier.
2. **Milestone 2 (Done)**: OpenQASM 3.0 backend, classical `IF` feed-forward syntax, `REPEAT` block unrolling, and `CZ`/`SWAP` basis decomposition pass.
3. **Milestone 3 (Done)**: Clifford-only Stim export backend, multi-round bit-flip quantum repetition-code Stim circuit generator (`DETECTOR` / `OBSERVABLE_INCLUDE`), and Python/PyMatching MWPM interop script.
4. **Milestone 4 (Done)**: Abstract, vendor-neutral trapped-ion hardware model (`TrappedIonDevice`), linear QCCD mapper/scheduler with shuttling, motional-heating-triggered cooling, durations, and independent-error fidelity estimation (`--backend trapped-ion`).
5. **Milestone 5 (Done)**: Rotated planar surface-code (`memory-Z`) Stim circuit generator with programmatically verified stabilizer commutation (`d = 3, 5, 7`), plus reproducible CLI benchmark suite (`qubitforge bench`).
