# Owner decisions and open questions

The owner (Peter) supplied the specification on 2026-11-27 and decided the
following the same evening, while it was being folded into the Elm fork's
plan. These amend the specification where they conflict with it; the
specification files themselves are kept as given.

## Decided (2026-11-27)

- **Policies decide totality.** "The spec says that you can define a
  policy, and the policy could (and should) be able to enforce decisions
  such as this. If it doesn't, we should modify the spec to make it
  possible." "This" is the Elm consumer's requirement that `+`, `-`, `*`
  and comparisons always return a number, never a Maybe or Result. So:
  - section 3.3's per-operation execution limit must allow "none" for a
    total policy (running out of memory is then a host failure, as for any
    program);
  - section 5.1's saturation must be allowed to return a plain value of the
    type (not a marked clipped result) under a total policy;
  - a total policy may offer an infallible comparison.
- **Example total policy to support:** every result is finite and between
  -MAX and +MAX; a result beyond them saturates to ±MAX; a nonzero result
  smaller in magnitude than MIN becomes ±MIN.
- **In-range results that do not fit** (for example 1/3 times a large odd
  number) round to the **best rational approximation** whose components
  fit, the continued-fraction best approximation, with a fixed tie rule.
- **Binary exponent**, as the spec says (odd numerator and denominator times
  2^e). No comparison of decimal or base-256 exponents.
- **Exact carries a numerator and a denominator** (and the exponent).
- **The math is in Rust, compiled to WASM**, called from the Elm fork's
  new interface through a thin kernel bridge.
- **Fast paths for 16, 32, 64 and 128 bits**; the unlimited profile uses a
  bignum for the mantissas.
- **This core has its own repository** (this one), consumed by the Elm
  fork as a pinned flake input.
- **Consider Rust's own proof tooling before Lean 4.** "Rust has some proof
  tooling of its own now; that might help without having to reach for Lean
  4." Evaluate verifiers that check the Rust code itself (for example Verus,
  Kani, Creusot, Prusti) against proving a Lean model tied to the Rust by
  differential testing, and recommend one with evidence.
- **Experiment with Exact(64) and Exact(128)** before freezing the layout.

## Leaning, to confirm

- **Width means total storage, aligned with machine words.** The spec's
  budget counts all bits together (`2 + bits(n) + bits(d) + bits(|e|)`), so
  2^64 - 1 does not fit a 64-bit budget. The owner then described a packed
  word: a signed exponent field (7 bits for 64, giving -64..+63) and the
  rest for the mantissa. With a numerator and a denominator sharing the
  mantissa, the packing must also record where the numerator ends (about
  6 bits for 64), partly paid back because both are odd and start with a 1
  bit. The owner felt 64 bits is cramped and asked whether **128 bits
  should be the default**, lining up with machine words for speed. Proposed
  answer: yes, default 128 (two 64-bit words, native `u128` in Rust; WASM
  has only 64-bit integers, so 128-bit operations cost more there), and
  measure 64 against 128 before freezing it. The spec allows such a packed
  layout as a distinct, versioned budget profile (section 3.1).

## Measured 2026-11-28, layout still open

Four candidate words were implemented and timed. The write-up is
[exact-64-128-experiment.md](exact-64-128-experiment.md). Short version:
a 64-bit word balances at about 7 decimal digits per component (one-sided
maximum 45 or 46 bits); a 128-bit word balances at about 16 digits
(one-sided maximum 103 or 107 bits). On a Threadripper 3990X the small
operations landed near 90–160 ns natively and near 230–450 ns under
Wasmtime 50, with no stable extra penalty for the 128-bit word on those
inputs. `1/10^k` fits through k=19 in both 64-bit profiles and through
k=46 in exact128-e8. Overflow in this experiment returns `DoesNotFit`.
Saturation to ±MAX and ±MIN is still an open policy. The smoke WASM
exports are a build check. The Elm ABI is still ahead.

## Open questions for the owner

- The exact packed layout per width: exponent width, how the
  numerator/denominator split is encoded, and the resulting MAX and MIN.
  One measured candidate is in
  [exact-64-128-experiment.md](exact-64-128-experiment.md). Choosing it is still open.
- Whether fixed-width profiles replace the spec's logical budget or sit
  beside it as another profile kind.
- The default overflow policy for each profile (typed error, symbolic
  Exceeded, or saturation).
- Whether the GitHub repository is public or private (none exists yet).
