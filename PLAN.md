# PLAN

Completed items move to `docs/PLAN_LOG.md`; background lives in `docs/plan_context/`.
The specification is in `docs/spec/`; owner decisions amending it are in `docs/plan_context/owner-decisions.md`.

## Foundation

- [x] Pinned Nix flake with the Rust toolchain and the wasm32-unknown-unknown target; `nix build` builds the native crate and the WASM module; one `./test` entry point running every check (done 2026-11-28 00:32 EST; commit 8e1ae14)
- [x] Mechatron Prime CI targets once a GitHub repository exists (owner to decide public or private). Answer: public at github.com/pmarreck/pdea, same visibility as the Elm client; CI builds checks.x86_64-linux.pdea and the badge is passing. The flake does not yet list the other four platforms (context: .mechatron-prime/targets; done 2026-11-28 09:54 EST; commit f870711)

## M0: freeze semantics and golden vectors (spec section 12)

- [x] Experiment with Exact(64) and Exact(128) packed forms before freezing the layout: what each can represent (MAX, MIN, how numerator and denominator share the mantissa) and how fast each is natively and in WASM (owner request 2026-11-27 23:40). Answer: four unfrozen profiles; a 64-bit word balances near 24-bit components and reaches 1/10^19, a 128-bit word balances near 52–54 bits and exact128-e8 reaches 1/10^46; small ops are about 90–160 ns native and about 230–450 ns in Wasmtime, with no stable extra 128-bit penalty on those inputs; layout remains open (context: docs/plan_context/exact-64-128-experiment.md; done 2026-11-28 00:32 EST; commit 8e1ae14)
- [ ] Write the amended specification: total policies, saturation to ±MAX and ±MIN, best rational approximation inside the range, and the packed fixed-width profiles (context: docs/plan_context/owner-decisions.md)
- [ ] Golden vectors for canonical normalization, bit cost, parsing and exceptional states, checked against an independent rational implementation (spec section 13)

## M1: native exact core

- [ ] Checked constructors, eager canonicalization, exact + - * /, comparison, sign, bit cost and typed errors, with unlimited and finite budgets
- [ ] Differential fuzzing against an independent rational oracle (num-rational or another backend), with bounded exponents

## M2: policies, coercion and fast paths

- [ ] Symbolic Exceeded states, coercion, promotion, saturation and the total policies
- [ ] Fixed-width fast paths for 16, 32, 64 and 128 bits; bignum for unlimited; measure 64 against 128 as the default width

## M3: WASM and cross-target conformance

- [x] Phase-A WASM ABI version 2: 40-byte canonical records, checked and total arithmetic, and pdea_profile, with exact128-e8 as the default module and exact128-e12 built beside it (context: docs/plan_context/phase-a-abi.md; done 2026-11-28 02:11 EST; commit 3787fac)
- [ ] Cold start and boundary overhead of the phase-A WASM module, and the spec's golden vectors run natively and in Wasmtime (context: docs/plan_context/phase-a-abi.md)

## Proofs

- [ ] Choose the proof approach: Rust verification tools that check the code itself (Verus, Kani, Creusot, Prusti) or Lean 4 with differential testing; the owner suggests trying Rust's own tooling first (owner 2026-11-27 23:45)
- [ ] Prove normalization uniqueness, each operation against rational arithmetic, rounding bounds and monotone budget acceptance with the chosen tooling
