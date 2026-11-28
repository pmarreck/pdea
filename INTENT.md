# Intent

PDEA (Policy-Driven Exact Arithmetic) is a deterministic exact rational
arithmetic core written in Rust, usable natively and compiled to WebAssembly.

> Exactness by default. Approximation by permission. Resource consumption by
> policy.

## Purpose

- Represent rational numbers exactly as `(n / d) * 2^e` in a canonical form,
  under explicit, typed policies for size, overflow, approximation and work.
- Never lose information silently. Where a policy permits loss (saturation,
  rounding), the policy says so and the result is still a well-defined value.
- Let a policy make the ordinary operations total (`+`, `-`, `*` and
  comparisons always return a value), because the first consumer needs that.
- Give every target the same results: native Rust, WASM in browsers, and
  later other languages.

## First consumer

The [Elm compiler fork](https://github.com/pmarreck/elm-compiler) adds a
built-in `Exact` numeric type whose arithmetic runs in this core's WASM
build, called through a small trusted kernel bridge. The fork consumes this
repository as a pinned flake input. The Elm side (types, literals,
operators, kernel bridge) lives in the fork; this repository owns the
arithmetic, the policies, the WASM ABI and the conformance vectors both
sides test against.

## Scope

- The specification in [docs/spec/](docs/spec/) (v0.1 plus the Elm
  addendum v0.2), as amended by the owner decisions in
  [docs/plan_context/owner-decisions.md](docs/plan_context/owner-decisions.md).
- Fixed-width profiles aligned with machine words (16, 32, 64, 128 bits)
  with fast paths, and an unlimited profile backed by a bignum.
- Fuzzing against an independent rational oracle, and Lean 4 proofs of the
  arithmetic and rounding against the same specification.
- Measured performance: native, WASM, and the JavaScript boundary.

## Non-goals

Those of spec v0.1 section 1.1 (a computer algebra system, exact reals,
replacing hardware floating point everywhere, constant-time cryptography),
and anything that changes the meaning of existing Elm `Int` or `Float` code.
