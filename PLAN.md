# PLAN

Completed items move to `docs/PLAN_LOG.md`; background lives in `docs/plan_context/`.
The specification is in `docs/spec/`; owner decisions amending it are in `docs/plan_context/owner-decisions.md`.

## Foundation

- [ ] Pinned Nix flake with the Rust toolchain and the wasm32-unknown-unknown target; `nix build` builds the native crate and the WASM module; one `./test` entry point running every check
- [ ] Mechatron Prime CI targets once a GitHub repository exists (owner to decide public or private)

## M0: freeze semantics and golden vectors (spec section 12)

- [ ] Experiment with Exact(64) and Exact(128) packed forms before freezing the layout: what each can represent (MAX, MIN, how numerator and denominator share the mantissa) and how fast each is natively and in WASM (owner request 2026-11-27 23:40; context: docs/plan_context/owner-decisions.md)
- [ ] Write the amended specification: total policies, saturation to ±MAX and ±MIN, best rational approximation inside the range, and the packed fixed-width profiles (context: docs/plan_context/owner-decisions.md)
- [ ] Golden vectors for canonical normalization, bit cost, parsing and exceptional states, checked against an independent rational implementation (spec section 13)

## M1: native exact core

- [ ] Checked constructors, eager canonicalization, exact + - * /, comparison, sign, bit cost and typed errors, with unlimited and finite budgets
- [ ] Differential fuzzing against an independent rational oracle (num-rational or another backend), with bounded exponents

## M2: policies, coercion and fast paths

- [ ] Symbolic Exceeded states, coercion, promotion, saturation and the total policies
- [ ] Fixed-width fast paths for 16, 32, 64 and 128 bits; bignum for unlimited; measure 64 against 128 as the default width

## M3: WASM and cross-target conformance

- [ ] WASM build with a versioned, length-delimited ABI; identical golden vectors natively and in a WASM runtime; measure module size, cold start and boundary overhead

## Proofs

- [ ] Choose the proof approach: Rust verification tools that check the code itself (Verus, Kani, Creusot, Prusti) or Lean 4 with differential testing; the owner suggests trying Rust's own tooling first (owner 2026-11-27 23:45)
- [ ] Prove normalization uniqueness, each operation against rational arithmetic, rounding bounds and monotone budget acceptance with the chosen tooling
